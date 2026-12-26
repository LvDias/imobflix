use shared_kernel::{UseCaseError, pasted_line};
use time::OffsetDateTime;
use uuid::Uuid;

use super::MarketingConsent;
use crate::enterprise::value_objects::{Email, Phone, refuse_disposable};

pub const TERMS_VERSION: &str = "0.1";

const MAX_NAME_CHARS: usize = 120;

pub struct SignUpData<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub phone: &'a str,
    pub terms: bool,
    pub terms_version: &'a str,
    pub marketing_consent: bool,
    pub marketing_consent_version: &'a str,
}

pub struct SignUp {
    id: Uuid,
    name: String,
    email: Email,
    phone: Phone,
    terms_version: String,
    marketing_consent: bool,
    created_at: OffsetDateTime,
}

impl SignUp {
    pub fn new(
        data: SignUpData<'_>,
        terms_in_force: &str,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        let name = pasted_line(data.name);
        let name = name.trim();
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
        refuse_disposable(&email)?;
        let phone = Phone::parse(data.phone)?;
        if !data.terms {
            return Err(UseCaseError::validation(
                "terms",
                "Para continuar, aceite os termos.",
            ));
        }
        if data.terms_version != terms_in_force {
            return Err(UseCaseError::validation(
                "terms",
                "Os termos mudaram. Atualize a página, leia de novo e aceite.",
            ));
        }
        if data.marketing_consent {
            MarketingConsent::check_version(data.marketing_consent_version)?;
        }
        Ok(Self {
            id: Uuid::now_v7(),
            name: name.to_string(),
            email,
            phone,
            terms_version: data.terms_version.to_string(),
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

    pub fn terms_version(&self) -> &str {
        &self.terms_version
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
    use crate::enterprise::entities::MARKETING_CONSENT_VERSION;

    fn data() -> SignUpData<'static> {
        SignUpData {
            name: " Ana Inventada ",
            email: "Ana@Example.com",
            phone: "(62) 90000-0000",
            terms: true,
            terms_version: "0.1",
            marketing_consent: false,
            marketing_consent_version: "",
        }
    }

    #[test]
    fn a_valid_sign_up_keeps_the_trimmed_name() {
        let sign_up = SignUp::new(data(), TERMS_VERSION, clock::now()).unwrap();
        assert_eq!(sign_up.name(), "Ana Inventada");
        assert_eq!(sign_up.phone().as_e164(), "+5562900000000");
    }

    #[test]
    fn a_name_pasted_from_two_cells_becomes_one_line() {
        let longest = format!("{}\u{200b}", "a".repeat(120));
        for (name, kept) in [
            ("Ana\tInventada", "Ana Inventada"),
            ("\tAna\u{200b} Inventada\t", "Ana Inventada"),
            (longest.as_str(), &longest[..120]),
        ] {
            let sign_up =
                SignUp::new(SignUpData { name, ..data() }, TERMS_VERSION, clock::now()).unwrap();
            assert_eq!(sign_up.name(), kept);
        }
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
                    name: "Ana\tInventada\nBcc",
                    ..data()
                },
                "name",
            ),
            (
                SignUpData {
                    name: "\u{200b}\t",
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
            (
                SignUpData {
                    terms_version: "0.0",
                    ..data()
                },
                "terms",
            ),
            (
                SignUpData {
                    terms_version: "",
                    ..data()
                },
                "terms",
            ),
            (
                SignUpData {
                    marketing_consent: true,
                    marketing_consent_version: "0.0",
                    ..data()
                },
                "marketing_consent",
            ),
            (
                SignUpData {
                    marketing_consent: true,
                    ..data()
                },
                "marketing_consent",
            ),
        ] {
            let error = SignUp::new(invalid, TERMS_VERSION, clock::now())
                .err()
                .unwrap();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn the_accepted_version_is_the_one_shown_on_the_legal_pages() {
        let legal = include_str!("../../../../../../frontend/lib/legal.ts");
        assert!(legal.contains(&format!("number: \"{TERMS_VERSION}\"")));
        assert!(legal.contains(&format!(
            "marketingConsentVersion = \"{MARKETING_CONSENT_VERSION}\""
        )));
    }
}
