use shared_kernel::UseCaseError;
use uuid::Uuid;

pub const MAX_PHOTO_BYTES: usize = 20 * 1024 * 1024;
pub const CAPTION: usize = 120;
const WIDTHS: [u32; 4] = [320, 640, 1024, 1920];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoKind {
    Property,
    Development,
    FloorPlan,
}

impl PhotoKind {
    pub fn max_photos(self) -> usize {
        match self {
            Self::Property | Self::Development => 40,
            Self::FloorPlan => 5,
        }
    }

    /// What the person calls it: a plan or a perspective is not a photo.
    pub fn word(self) -> &'static str {
        match self {
            Self::Property => "foto",
            Self::Development | Self::FloorPlan => "imagem",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoOwner {
    Property(Uuid),
    Development(Uuid),
    FloorPlan { development_id: Uuid, id: Uuid },
}

impl PhotoOwner {
    pub fn kind(self) -> PhotoKind {
        match self {
            Self::Property(_) => PhotoKind::Property,
            Self::Development(_) => PhotoKind::Development,
            Self::FloorPlan { .. } => PhotoKind::FloorPlan,
        }
    }

    pub fn id(self) -> Uuid {
        match self {
            Self::Property(id) | Self::Development(id) | Self::FloorPlan { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhotoVersion {
    pub width: u32,
    pub height: u32,
}

impl PhotoVersion {
    /// From the smallest to the largest, never larger than the photo.
    pub fn of(width: u32, height: u32) -> Vec<Self> {
        let mut widths = WIDTHS.map(|target| target.min(width)).to_vec();
        widths.dedup();
        widths
            .into_iter()
            .map(|target| Self {
                width: target,
                height: scaled(height, target, width),
            })
            .collect()
    }
}

fn scaled(height: u32, target: u32, width: u32) -> u32 {
    let whole = u64::from(width.max(1));
    let height = (u64::from(height) * u64::from(target) + whole / 2) / whole;
    u32::try_from(height).unwrap_or(u32::MAX).max(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoType {
    Jpg,
    Png,
    Webp,
}

impl PhotoType {
    pub const ALL: [Self; 3] = [Self::Jpg, Self::Png, Self::Webp];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jpg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

pub struct PhotoFile {
    bytes: Vec<u8>,
    photo_type: PhotoType,
}

impl PhotoFile {
    pub fn parse(bytes: Vec<u8>, kind: PhotoKind) -> Result<Self, UseCaseError> {
        if bytes.len() > MAX_PHOTO_BYTES {
            return Err(Self::too_large(kind));
        }
        let photo_type = match bytes.as_slice() {
            [0xFF, 0xD8, 0xFF, ..] => PhotoType::Jpg,
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => PhotoType::Png,
            bytes if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => {
                PhotoType::Webp
            }
            bytes => return Err(refused(bytes, kind)),
        };
        Ok(Self { bytes, photo_type })
    }

    pub fn too_large(kind: PhotoKind) -> UseCaseError {
        let message = format!("A {} passa de 20 MB.", kind.word());
        UseCaseError::validation("file", &message)
    }

    pub fn photo_type(&self) -> PhotoType {
        self.photo_type
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

fn refused(bytes: &[u8], kind: PhotoKind) -> UseCaseError {
    let is_heic = bytes.get(4..8) == Some(b"ftyp")
        && bytes.get(8..12).is_some_and(|brand| {
            [
                b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
            ]
            .iter()
            .any(|known| brand == *known)
        });
    let message = match (is_heic, kind) {
        (false, _) => "Este arquivo não é JPG, PNG ou WebP.",
        (true, PhotoKind::Property) => {
            "Fotos HEIC ainda não são aceitas. Envie em JPG, PNG ou WebP."
        }
        (true, _) => "Imagens HEIC ainda não são aceitas. Envie em JPG, PNG ou WebP.",
    };
    UseCaseError::validation("file", message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_comes_from_the_content_and_heic_has_its_own_message() {
        for (bytes, expected) in [
            (&[0xFF, 0xD8, 0xFF, 0xE0][..], PhotoType::Jpg),
            (b"\x89PNG\r\n\x1a\n\0\0", PhotoType::Png),
            (b"RIFF\x24\0\0\0WEBPVP8 ", PhotoType::Webp),
        ] {
            let file = PhotoFile::parse(bytes.to_vec(), PhotoKind::Property).unwrap();
            assert_eq!(file.photo_type(), expected);
        }
        let message = |bytes: &[u8], kind| {
            let error = PhotoFile::parse(bytes.to_vec(), kind).err().unwrap();
            assert_eq!(error.status().as_u16(), 422);
            error.body().error.message
        };
        for bytes in [
            &b""[..],
            b"%PDF-1.7",
            b"RIFF\x24\0\0\0WAVE",
            b"<svg/>",
            b"RIFF",
        ] {
            let message = message(bytes, PhotoKind::Property);
            assert_eq!(message, "Este arquivo não é JPG, PNG ou WebP.");
        }
        for bytes in [b"\0\0\0\x18ftypheic\0\0", b"\0\0\0\x18ftypmif1\0\0"] {
            assert!(message(bytes, PhotoKind::Property).starts_with("Fotos HEIC"));
            for kind in [PhotoKind::Development, PhotoKind::FloorPlan] {
                assert!(message(bytes, kind).starts_with("Imagens HEIC"));
            }
        }
    }

    #[test]
    fn twenty_megabytes_pass_and_one_byte_more_does_not() {
        let mut bytes = vec![0xFF, 0xD8, 0xFF];
        bytes.resize(MAX_PHOTO_BYTES, 0);
        assert!(PhotoFile::parse(bytes.clone(), PhotoKind::Property).is_ok());
        bytes.push(0);
        for (kind, expected) in [
            (PhotoKind::Property, "A foto passa de 20 MB."),
            (PhotoKind::FloorPlan, "A imagem passa de 20 MB."),
        ] {
            let error = PhotoFile::parse(bytes.clone(), kind).err().unwrap();
            assert_eq!(error.body().error.message, expected);
        }
    }

    #[test]
    fn no_version_is_larger_than_the_photo() {
        let sizes = |width, height| -> Vec<(u32, u32)> {
            let versions = PhotoVersion::of(width, height).into_iter();
            versions.map(|size| (size.width, size.height)).collect()
        };
        assert_eq!(
            sizes(4000, 3000),
            [(320, 240), (640, 480), (1024, 768), (1920, 1440)]
        );
        assert_eq!(sizes(1024, 10), [(320, 3), (640, 6), (1024, 10)]);
        assert_eq!(sizes(500, 700), [(320, 448), (500, 700)]);
        assert_eq!(sizes(200, 1), [(200, 1)]);
        assert_eq!(sizes(16_383, 1)[0], (320, 1));
    }
}
