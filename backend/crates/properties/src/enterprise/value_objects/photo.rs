use shared_kernel::{HEIC_REFUSED, UseCaseError, is_heic};
use uuid::Uuid;

pub const MAX_PHOTO_BYTES: usize = 20 * 1024 * 1024;
pub const CAPTION: usize = 120;
/// Of all the versions of a photo together. Held until they are ready, so none may take more.
pub const MAX_VERSIONS_BYTES: i64 = 6_000_000;
const WIDTHS: [u32; 4] = [320, 640, 1024, LARGEST];
const LARGEST: u32 = 1920;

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
    /// From the smallest to the largest, never larger than the photo. One much taller than wide has
    /// narrower ones, with the same pixels as one of 2 by 3. The largest may always have the pixels of
    /// 1920 by 2880, or a narrow photo would lose what it has.
    pub fn of(width: u32, height: u32) -> Vec<Self> {
        let mut widths = WIDTHS.map(|target| target.min(width)).to_vec();
        widths.dedup();
        let last = widths.len() - 1;
        widths
            .into_iter()
            .enumerate()
            .map(|(place, target)| {
                let side = u64::from(if place == last { LARGEST } else { target });
                Self::within(side * side * 3 / 2, target, (width, height))
            })
            .collect()
    }

    /// One for each width, never larger than the photo.
    pub fn at_widths(widths: &[u32], (width, height): (u32, u32)) -> Vec<Self> {
        let sized = |target: &u32| {
            let target = (*target).min(width).max(1);
            Self {
                width: target,
                height: scaled(height, target, width),
            }
        };
        widths.iter().map(sized).collect()
    }

    fn within(max_pixels: u64, target: u32, (width, height): (u32, u32)) -> Self {
        let whole = Self {
            width: target,
            height: scaled(height, target, width),
        };
        if u64::from(whole.width) * u64::from(whole.height) <= max_pixels {
            return whole;
        }
        let narrower = (max_pixels * u64::from(width) / u64::from(height)).isqrt();
        let narrower = u32::try_from(narrower).unwrap_or(target).max(1);
        let tallest = u32::try_from(max_pixels / u64::from(narrower)).unwrap_or(u32::MAX);
        Self {
            width: narrower,
            height: scaled(height, narrower, width).min(tallest),
        }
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
        let message = format!(
            "A {} passa de 20 MB. Envie uma versão menor ou um print dela.",
            kind.word()
        );
        UseCaseError::validation("file", &message)
    }

    pub fn too_many_pixels(kind: PhotoKind) -> UseCaseError {
        let message = format!(
            "A {} é grande demais. Envie uma versão menor ou um print dela.",
            kind.word()
        );
        UseCaseError::validation("file", &message)
    }

    pub fn unreadable(kind: PhotoKind) -> UseCaseError {
        let message = format!(
            "Não foi possível ler esta {}. Envie outra versão ou um print dela.",
            kind.word()
        );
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
    let message = match (is_heic(bytes), kind) {
        (false, _) => "Este arquivo não é JPG, PNG ou WebP.",
        (true, PhotoKind::Property) => HEIC_REFUSED,
        (true, _) => {
            "Imagens HEIC ainda não são aceitas. Envie em JPG, ou tire um print da imagem e envie o print."
        }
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
            (
                PhotoKind::Property,
                "A foto passa de 20 MB. Envie uma versão menor ou um print dela.",
            ),
            (
                PhotoKind::FloorPlan,
                "A imagem passa de 20 MB. Envie uma versão menor ou um print dela.",
            ),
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

    #[test]
    fn a_very_tall_photo_is_reduced_whole_and_no_version_passes_its_pixels() {
        let sizes = |width, height| -> Vec<(u32, u32)> {
            let versions = PhotoVersion::of(width, height).into_iter();
            versions.map(|size| (size.width, size.height)).collect()
        };
        // An A1 or an A2 standing, and the tallest that keeps the width.
        assert_eq!(sizes(4961, 7016)[3], (1920, 2715));
        assert_eq!(
            sizes(1920, 2880),
            [(320, 480), (640, 960), (1024, 1536), (1920, 2880)]
        );
        assert_eq!(sizes(1920, 16_383)[3], (805, 6869));
        // Narrow, but with few pixels: it stays as it was sent.
        assert_eq!(sizes(330, 16_383)[1], (330, 16_383));
        for (width, height) in [
            (1920, 2881),
            (1920, 16_383),
            (3000, 16_383),
            (700, 16_383),
            (321, 16_383),
            (320, 16_383),
            (1, 16_383),
        ] {
            let versions = sizes(width, height);
            let largest = versions[versions.len() - 1];
            assert!(largest.0 * largest.1 <= 1920 * 2880, "{width} {largest:?}");
            for (one, target) in versions[..versions.len() - 1].iter().zip(WIDTHS) {
                assert!(one.0 * one.1 <= target * target * 3 / 2, "{width} {one:?}");
            }
            // Each one is a file named by its width.
            assert!(versions.windows(2).all(|pair| pair[0].0 < pair[1].0));
            for (w, h) in versions {
                let shape = f64::from(h) / f64::from(w) * f64::from(width) / f64::from(height);
                assert!((shape - 1.0).abs() < 0.02, "{width} {w}x{h}");
            }
        }
    }
}
