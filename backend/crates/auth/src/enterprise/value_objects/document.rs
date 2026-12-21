use std::fmt;

use shared_kernel::UseCaseError;

const CPF_WEIGHTS: [u32; 10] = [11, 10, 9, 8, 7, 6, 5, 4, 3, 2];
const CNPJ_WEIGHTS: [u32; 13] = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
const CHECK_DIGITS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentType {
    Cpf,
    Cnpj,
}

impl DocumentType {
    pub fn as_str(self) -> &'static str {
        match self {
            DocumentType::Cpf => "cpf",
            DocumentType::Cnpj => "cnpj",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [DocumentType::Cpf, DocumentType::Cnpj]
            .into_iter()
            .find(|document_type| document_type.as_str() == value)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Document {
    document_type: DocumentType,
    number: String,
}

impl Document {
    pub fn parse(document_type: DocumentType, value: &str) -> Result<Self, UseCaseError> {
        let number: String = value
            .chars()
            .filter(|c| !matches!(c, '.' | '-' | '/') && !c.is_whitespace())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let (valid, message) = match document_type {
            DocumentType::Cpf => (
                number.bytes().all(|b| b.is_ascii_digit())
                    && has_valid_digits(&number, &CPF_WEIGHTS),
                "CPF inválido. Confira os números.",
            ),
            DocumentType::Cnpj => (
                has_valid_digits(&number, &CNPJ_WEIGHTS),
                "CNPJ inválido. Confira os caracteres.",
            ),
        };
        if !valid {
            return Err(UseCaseError::validation("document", message));
        }
        Ok(Self {
            document_type,
            number,
        })
    }

    pub fn restore(document_type: DocumentType, number: String) -> Self {
        Self {
            document_type,
            number,
        }
    }

    pub fn document_type(&self) -> DocumentType {
        self.document_type
    }

    pub fn number(&self) -> &str {
        &self.number
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Document({}, ..)", self.document_type.as_str())
    }
}

fn has_valid_digits(number: &str, weights: &[u32]) -> bool {
    let bytes = number.as_bytes();
    if bytes.len() != weights.len() + 1
        || !bytes
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        || bytes.windows(2).all(|pair| pair[0] == pair[1])
    {
        return false;
    }
    let base = bytes.len() - CHECK_DIGITS;
    (base..bytes.len()).all(|position| {
        let sum: u32 = bytes[..position]
            .iter()
            .zip(&weights[weights.len() - position..])
            .map(|(byte, weight)| u32::from(byte - b'0') * weight)
            .sum();
        let digit = match sum % 11 {
            0 | 1 => 0,
            remainder => 11 - remainder,
        };
        u32::from(bytes[position] - b'0') == digit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cnpj_accepts_numeric_and_alphanumeric_with_or_without_mask() {
        for (value, number) in [
            ("12ABC34501DE35", "12ABC34501DE35"),
            ("12.abc.345/01de-35", "12ABC34501DE35"),
            ("00000000E08G12", "00000000E08G12"),
            ("00.000.000/E08G-12", "00000000E08G12"),
            ("12345678000A08", "12345678000A08"),
            ("62658737000153", "62658737000153"),
            (" 62.658.737/0001-53 ", "62658737000153"),
        ] {
            let document = Document::parse(DocumentType::Cnpj, value).unwrap();
            assert_eq!(document.number(), number);
            assert_eq!(document.document_type(), DocumentType::Cnpj);
        }
    }

    #[test]
    fn cpf_accepts_with_or_without_mask() {
        for value in ["529.982.247-25", "52998224725"] {
            let document = Document::parse(DocumentType::Cpf, value).unwrap();
            assert_eq!(document.number(), "52998224725");
        }
    }

    #[test]
    fn wrong_documents_return_422_on_document() {
        for (document_type, value, message) in [
            (DocumentType::Cnpj, "00000000000000", "CNPJ"),
            (DocumentType::Cnpj, "62658737000154", "CNPJ"),
            (DocumentType::Cnpj, "62658737000163", "CNPJ"),
            (DocumentType::Cnpj, "12ABC34501DEA5", "CNPJ"),
            (DocumentType::Cnpj, "12ÁBC34501DE35", "CNPJ"),
            (DocumentType::Cnpj, "52998224725", "CNPJ"),
            (DocumentType::Cnpj, "", "CNPJ"),
            (DocumentType::Cpf, "52998224724", "CPF"),
            (DocumentType::Cpf, "52998224735", "CPF"),
            (DocumentType::Cpf, "11111111111", "CPF"),
            (DocumentType::Cpf, "5299822472A", "CPF"),
            (DocumentType::Cpf, "62658737000153", "CPF"),
            (DocumentType::Cpf, "", "CPF"),
        ] {
            let error = Document::parse(document_type, value)
                .unwrap_err()
                .body()
                .error;
            assert_eq!(error.field.as_deref(), Some("document"), "{value}");
            assert!(error.message.starts_with(message), "{value}");
        }
    }

    #[test]
    fn debug_hides_the_number() {
        let document = Document::parse(DocumentType::Cpf, "52998224725").unwrap();
        assert_eq!(format!("{document:?}"), "Document(cpf, ..)");
        assert_eq!(DocumentType::parse("cpf"), Some(DocumentType::Cpf));
        assert_eq!(DocumentType::parse("rg"), None);
    }
}
