use shared_kernel::UseCaseError;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }
    };
}

macro_rules! listed_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        text_enum!($name { $($variant => $text),+ });

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
    };
}

macro_rules! chosen_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        listed_enum!($name { $($variant => $text),+ });

        impl $name {
            pub fn parse(field: &str, value: &str) -> Result<Self, UseCaseError> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|option| option.as_str() == value)
                    .ok_or_else(|| {
                        UseCaseError::validation(field, "Escolha uma opção da lista.")
                    })
            }
        }
    };
}

macro_rules! optional_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        chosen_enum!($name { $($variant => $text),+ });

        impl $name {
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

optional_enum!(CreciType {
    Individual => "individual",
    Company => "company",
    Secondary => "secondary",
    Intern => "intern",
});

optional_enum!(CreciStatus {
    Active => "active",
    Suspended => "suspended",
    Cancelled => "cancelled",
});

chosen_enum!(CreciCheckDecision {
    Approved => "approved",
    Refused => "refused",
    Suspended => "suspended",
});

chosen_enum!(CreciCheckReason {
    CardUnreadable => "card_unreadable",
    RegistrationDiffers => "registration_differs",
    NameDiffers => "name_differs",
    NotFound => "not_found",
    NotActive => "not_active",
    Reported => "reported",
    Other => "other",
});

chosen_enum!(CreciCheckSource {
    Search => "council_search",
    Certificate => "council_certificate",
    Contact => "council_contact",
});

chosen_enum!(CreciCheckEventKind {
    Asked => "asked",
    CardOpened => "card_opened",
    CardShown => "card_shown",
    Approved => "approved",
    Refused => "refused",
    Suspended => "suspended",
});

optional_enum!(AccountType {
    Checking => "checking",
    Savings => "savings",
});

optional_enum!(PixKeyType {
    Cpf => "cpf",
    Cnpj => "cnpj",
    Email => "email",
    Phone => "phone",
    Random => "random",
});

listed_enum!(ProfileStep {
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

listed_enum!(PublishingItem {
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

chosen_enum!(SensitiveField {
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
