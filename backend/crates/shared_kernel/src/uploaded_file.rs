use axum::extract::Query;
use axum::http::{HeaderMap, Uri};
use serde::Deserialize;

use crate::UseCaseError;

pub const MAX_FILE_BYTES: usize = 20 * 1024 * 1024;
pub const HEIC_REFUSED: &str =
    "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print.";
const HEIC_DOCUMENT_REFUSED: &str = "Fotos HEIC ainda não são aceitas. Envie o documento em PDF, ou a foto em JPG. No iPhone, o app Notas escaneia em PDF.";
const FILE_NAME_HEADER: &str = "x-file-name";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileType {
    Pdf,
    Jpg,
    Png,
    Webp,
}

impl FileType {
    const ALL: [Self; 4] = [Self::Pdf, Self::Jpg, Self::Png, Self::Webp];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Jpg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|option| option.as_str() == value)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }
}

#[derive(Deserialize)]
struct FileName {
    file_name: String,
}

/// Percent-encoded in `X-File-Name`, because addresses reach logs.
pub fn file_name_of_headers(headers: &HeaderMap) -> Result<String, UseCaseError> {
    headers
        .get(FILE_NAME_HEADER)
        .and_then(|encoded| encoded.to_str().ok())
        .and_then(|encoded| format!("/?file_name={encoded}").parse::<Uri>().ok())
        .and_then(|uri| Query::<FileName>::try_from_uri(&uri).ok())
        .map(|Query(query)| query.file_name)
        .ok_or_else(|| UseCaseError::validation("file_name", "Informe o nome do arquivo."))
}

/// The photo of an iPhone, which has its own message.
pub fn is_heic(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
        && bytes.get(8..12).is_some_and(|brand| {
            [
                b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
            ]
            .iter()
            .any(|known| brand == *known)
        })
}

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
            bytes => {
                let message = match is_heic(bytes) {
                    true => HEIC_DOCUMENT_REFUSED,
                    false => "Este arquivo não é PDF, JPG, PNG ou WebP.",
                };
                return Err(UseCaseError::validation("file", message));
            }
        };
        Ok(Self { bytes, file_type })
    }

    pub fn too_large() -> UseCaseError {
        UseCaseError::validation("file", "O arquivo passa de 20 MB. Envie uma versão menor.")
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
    fn the_photo_of_an_iphone_has_its_own_message() {
        let heic = b"\0\0\0\x18ftypheic\0\0\0\0".to_vec();
        let error = UploadedFile::parse(heic).err().unwrap();
        assert_eq!(error.body().error.message, HEIC_DOCUMENT_REFUSED);
    }

    #[test]
    fn the_stored_type_is_read_back() {
        for file_type in FileType::ALL {
            assert_eq!(FileType::parse(file_type.as_str()), Some(file_type));
        }
        assert_eq!(FileType::parse("image/gif"), None);
    }

    #[test]
    fn twenty_megabytes_pass_and_one_byte_more_does_not() {
        let mut bytes = b"%PDF-1.7".to_vec();
        bytes.resize(MAX_FILE_BYTES, 0);
        assert!(UploadedFile::parse(bytes.clone()).is_ok());
        bytes.push(0);
        let error = UploadedFile::parse(bytes).err().unwrap();
        assert_eq!(
            error.body().error.message,
            "O arquivo passa de 20 MB. Envie uma versão menor."
        );
    }
}
