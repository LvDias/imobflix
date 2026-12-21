use shared_kernel::UseCaseError;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(field: &str, value: &str) -> Result<Self, UseCaseError> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|option| option.as_str() == value)
                    .ok_or_else(|| {
                        UseCaseError::validation(field, "Escolha uma opção da lista.")
                    })
            }

            pub fn parse_optional(
                field: &str,
                value: Option<String>,
            ) -> Result<Option<Self>, UseCaseError> {
                value
                    .filter(|value| !value.is_empty())
                    .map(|value| Self::parse(field, &value))
                    .transpose()
            }
        }
    };
}

text_enum!(CreciType {
    Individual => "individual",
    Company => "company",
    Secondary => "secondary",
    Intern => "intern",
});

text_enum!(CreciStatus {
    Active => "active",
    Suspended => "suspended",
    Cancelled => "cancelled",
});

text_enum!(AccountType {
    Checking => "checking",
    Savings => "savings",
});

text_enum!(PixKeyType {
    Cpf => "cpf",
    Cnpj => "cnpj",
    Email => "email",
    Phone => "phone",
    Random => "random",
});

text_enum!(ProfileStep {
    Identification => "identification",
    Creci => "creci",
    Contact => "contact",
    ServiceArea => "service_area",
    Presentation => "presentation",
    BankDetails => "bank_details",
});

text_enum!(StepStatus {
    NotStarted => "not_started",
    Incomplete => "incomplete",
    Complete => "complete",
});

text_enum!(PublishingItem {
    Document => "document",
    Creci => "creci",
    Photo => "photo",
    Address => "address",
    ServiceArea => "service_area",
});

text_enum!(ProfileFile {
    Photo => "photo",
    CreciCard => "creci_card",
});

text_enum!(SensitiveField {
    Document => "document",
    CreciCard => "creci_card",
    BankName => "bank_name",
    BankBranch => "bank_branch",
    BankAccount => "bank_account",
    BankAccountType => "bank_account_type",
    PixKey => "pix_key",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_round_trip_and_refuse_anything_else() {
        for creci_type in CreciType::ALL {
            assert_eq!(
                CreciType::parse("type", creci_type.as_str()).unwrap(),
                *creci_type
            );
        }
        let error = CreciType::parse("type", "Estagiário").unwrap_err().body();
        assert_eq!(error.error.field.as_deref(), Some("type"));
        assert_eq!(
            CreciStatus::parse_optional("status", Some(String::new())).unwrap(),
            None
        );
        assert!(CreciStatus::parse_optional("status", Some("x".into())).is_err());
    }
}
