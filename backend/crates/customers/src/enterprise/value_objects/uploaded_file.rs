use shared_kernel::UseCaseError;

use super::FileType;

pub const MAX_FILE_BYTES: usize = 20 * 1024 * 1024;

pub struct UploadedFile {
    bytes: Vec<u8>,
    file_type: FileType,
}

impl UploadedFile {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, UseCaseError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Self::too_large());
        }
        let file_type = match bytes.as_slice() {
            [b'%', b'P', b'D', b'F', b'-', ..] => FileType::Pdf,
            [0xFF, 0xD8, 0xFF, ..] => FileType::Jpg,
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => FileType::Png,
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
            ] => FileType::Webp,
            _ => {
                return Err(UseCaseError::validation(
                    "file",
                    "Este arquivo não é PDF, JPG, PNG ou WebP.",
                ));
            }
        };
        Ok(Self { bytes, file_type })
    }

    pub fn too_large() -> UseCaseError {
        UseCaseError::validation("file", "O arquivo passa de 20 MB.")
    }

    pub fn file_type(&self) -> FileType {
        self.file_type
    }

    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_comes_from_the_content() {
        for (bytes, file_type) in [
            (b"%PDF-1.7".as_slice(), FileType::Pdf),
            (&[0xFF, 0xD8, 0xFF, 0xE0], FileType::Jpg),
            (b"\x89PNG\r\n\x1a\n\0\0", FileType::Png),
            (b"RIFF\x24\0\0\0WEBPVP8 ", FileType::Webp),
        ] {
            let file = UploadedFile::parse(bytes.to_vec()).unwrap();
            assert_eq!(file.file_type(), file_type);
        }
        for bytes in [
            b"".as_slice(),
            b"%PDF",
            b"GIF89a",
            b"PK\x03\x04",
            b"<html>%PDF-1.7",
            b"RIFF\x24\0\0\0WAVEfmt ",
        ] {
            let error = UploadedFile::parse(bytes.to_vec()).err().unwrap();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("file"));
        }
    }

    #[test]
    fn twenty_megabytes_pass_and_one_byte_more_does_not() {
        let mut bytes = b"%PDF-1.7".to_vec();
        bytes.resize(MAX_FILE_BYTES, 0);
        assert!(UploadedFile::parse(bytes.clone()).is_ok());
        bytes.push(0);
        let error = UploadedFile::parse(bytes).err().unwrap();
        assert_eq!(error.body().error.message, "O arquivo passa de 20 MB.");
    }
}
