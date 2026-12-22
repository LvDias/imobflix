use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::{Email, Phone, is_disposable};

pub const TERMS_VERSION: &str = "0.1";
pub const MARKETING_CONSENT_VERSION: &str = "0.1";

const MAX_NAME_CHARS: usize = 120;

pub struct SignUpData<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub phone: &'a str,
    pub terms: bool,
    pub marketing_consent: bool,
}

pub struct SignUp {
    id: Uuid,
    name: String,
    email: Email,
    phone: Phone,
    marketing_consent: bool,
    created_at: OffsetDateTime,
}

impl SignUp {
    pub fn new(data: SignUpData<'_>, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        let name = data.name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err(UseCaseError::validation("name", "Informe seu nome."));
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(UseCaseError::validation(
                "name",
                "Use no máximo 120 caracteres.",
            ));
        }
        let email = Email::parse(data.email)?;
        if is_disposable(&email) {
            return Err(UseCaseError::validation(
                "email",
                "Não aceitamos e-mails temporários. Use outro endereço.",
            ));
        }
        let phone = Phone::parse(data.phone)?;
        if !data.terms {
            return Err(UseCaseError::validation(
                "terms",
                "Para continuar, aceite os termos.",
            ));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            name: name.to_string(),
            email,
            phone,
            marketing_consent: data.marketing_consent,
            created_at: now,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn email(&self) -> &Email {
        &self.email
    }

    pub fn phone(&self) -> &Phone {
        &self.phone
    }

    pub fn marketing_consent(&self) -> bool {
        self.marketing_consent
    }

    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;

    fn data() -> SignUpData<'static> {
        SignUpData {
            name: " Ana Inventada ",
            email: "Ana@Example.com",
            phone: "(62) 90000-0000",
            terms: true,
            marketing_consent: false,
        }
    }

    #[test]
    fn a_valid_sign_up_keeps_the_trimmed_name() {
        let sign_up = SignUp::new(data(), clock::now()).unwrap();
        assert_eq!(sign_up.name(), "Ana Inventada");
        assert_eq!(sign_up.phone().as_e164(), "+5562900000000");
    }

    #[test]
    fn each_invalid_field_returns_422_on_itself() {
        let long_name = "a".repeat(121);
        for (invalid, field) in [
            (
                SignUpData {
                    name: "  ",
                    ..data()
                },
                "name",
            ),
            (
                SignUpData {
                    name: "Ana\r\nBcc",
                    ..data()
                },
                "name",
            ),
            (
                SignUpData {
                    name: &long_name,
                    ..data()
                },
                "name",
            ),
            (
                SignUpData {
                    email: "ana",
                    ..data()
                },
                "email",
            ),
            (
                SignUpData {
                    email: "ana@mailinator.com",
                    ..data()
                },
                "email",
            ),
            (
                SignUpData {
                    phone: "6230000000",
                    ..data()
                },
                "phone",
            ),
            (
                SignUpData {
                    terms: false,
                    ..data()
                },
                "terms",
            ),
        ] {
            let error = SignUp::new(invalid, clock::now()).err().unwrap();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn the_accepted_version_is_the_one_shown_on_the_legal_pages() {
        let legal = include_str!("../../../../../../frontend/lib/legal.ts");
        assert!(legal.contains(&format!("number: \"{TERMS_VERSION}\"")));
    }
}
