use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{Document, DocumentType, Email, Phone, PixKeyType};

const FIELD: &str = "pix_key";

#[derive(Clone, PartialEq, Eq)]
pub struct PixKey {
    key_type: PixKeyType,
    value: String,
}

impl PixKey {
    pub fn parse(key_type: &str, value: &str) -> Result<Self, UseCaseError> {
        let key_type = PixKeyType::parse(FIELD, key_type)?;
        let value = match key_type {
            PixKeyType::Cpf => {
                Document::parse(DocumentType::Cpf, value).map(|cpf| cpf.number().to_string())
            }
            PixKeyType::Cnpj => {
                Document::parse(DocumentType::Cnpj, value).map(|cnpj| cnpj.number().to_string())
            }
            PixKeyType::Email => Email::parse(value).map(|email| email.address().to_string()),
            PixKeyType::Phone => Phone::parse(value).map(|phone| phone.as_e164().to_string()),
            PixKeyType::Random => Uuid::parse_str(value.trim())
                .map(|key| key.to_string())
                .map_err(|_| {
                    UseCaseError::validation(FIELD, "Chave aleatória inválida. Copie do seu banco.")
                }),
        }
        .map_err(|error| UseCaseError::validation(FIELD, &error.body().error.message))?;
        Ok(Self { key_type, value })
    }

    pub fn restore(key_type: PixKeyType, value: String) -> Self {
        Self { key_type, value }
    }

    pub fn key_type(&self) -> PixKeyType {
        self.key_type
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_has_its_own_format() {
        for (key_type, value, expected) in [
            ("cpf", "529.982.247-25", "52998224725"),
            ("cnpj", "12.abc.345/01de-35", "12ABC34501DE35"),
            ("email", " ana@example.com ", "ana@example.com"),
            ("phone", "(62) 90000-0001", "+5562900000001"),
            (
                "random",
                "0F8FAD5B-D9CB-469F-A165-70867728950E",
                "0f8fad5b-d9cb-469f-a165-70867728950e",
            ),
        ] {
            assert_eq!(PixKey::parse(key_type, value).unwrap().value(), expected);
        }
        for (key_type, value) in [
            ("cpf", "62658737000153"),
            ("cnpj", "52998224725"),
            ("email", "ana"),
            ("phone", "3200-0000"),
            ("random", "123"),
            ("random", ""),
            ("rg", "123"),
        ] {
            let error = PixKey::parse(key_type, value).err().unwrap().body().error;
            assert_eq!(error.field.as_deref(), Some("pix_key"), "{key_type}");
        }
    }
}
