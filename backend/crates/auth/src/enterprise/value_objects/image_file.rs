use shared_kernel::{UseCaseError, is_heic};

use super::ProfileFile;

pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const HEIC_REFUSED: &str =
    "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print.";

pub struct ImageFile {
    bytes: Vec<u8>,
    extension: &'static str,
    content_type: &'static str,
}

impl ImageFile {
    pub fn parse(file: ProfileFile, bytes: Vec<u8>) -> Result<Self, UseCaseError> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(Self::too_large(file));
        }
        let (extension, content_type) = match bytes.as_slice() {
            [0xFF, 0xD8, 0xFF, ..] => ("jpg", "image/jpeg"),
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => ("png", "image/png"),
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => ("webp", "image/webp"),
            bytes => {
                let message = match is_heic(bytes) {
                    true => HEIC_REFUSED,
                    false => "Este arquivo não é uma imagem JPG, PNG ou WebP.",
                };
                return Err(UseCaseError::validation(file.as_str(), message));
            }
        };
        Ok(Self {
            bytes,
            extension,
            content_type,
        })
    }

    pub fn too_large(file: ProfileFile) -> UseCaseError {
        UseCaseError::validation(file.as_str(), "A foto passa de 10 MB. Escolha outra.")
    }

    pub fn extension(&self) -> &'static str {
        self.extension
    }

    pub fn content_type(&self) -> &'static str {
        self.content_type
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];
    const HEIC: &[u8] = b"\0\0\0\x18ftypheic\0\0\0\0";

    #[test]
    fn the_type_comes_from_the_content() {
        for (bytes, extension, content_type) in [
            (JPG, "jpg", "image/jpeg"),
            (b"\x89PNG\r\n\x1a\n\0\0", "png", "image/png"),
            (b"RIFF\x24\0\0\0WEBPVP8 ", "webp", "image/webp"),
        ] {
            let image = ImageFile::parse(ProfileFile::Photo, bytes.to_vec()).unwrap();
            assert_eq!(image.extension(), extension);
            assert_eq!(image.content_type(), content_type);
        }
        let error = ImageFile::parse(ProfileFile::CreciCard, HEIC.to_vec());
        assert_eq!(error.err().unwrap().body().error.message, HEIC_REFUSED);
        for bytes in [
            b"".as_slice(),
            b"GIF89a",
            b"%PDF-1.7",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            b"RIFF\x24\0\0\0WAVEfmt ",
        ] {
            let error = ImageFile::parse(ProfileFile::CreciCard, bytes.to_vec())
                .err()
                .unwrap()
                .body()
                .error;
            assert_eq!(error.field.as_deref(), Some("creci_card"));
            assert_eq!(
                error.message,
                "Este arquivo não é uma imagem JPG, PNG ou WebP."
            );
        }
    }

    #[test]
    fn ten_megabytes_pass_and_one_byte_more_does_not() {
        let mut bytes = JPG.to_vec();
        bytes.resize(MAX_IMAGE_BYTES, 0);
        assert!(ImageFile::parse(ProfileFile::Photo, bytes.clone()).is_ok());
        bytes.push(0);
        let error = ImageFile::parse(ProfileFile::Photo, bytes).err().unwrap();
        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(
            error.body().error.message,
            "A foto passa de 10 MB. Escolha outra."
        );
    }
}
