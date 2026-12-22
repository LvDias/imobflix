use std::fmt;

use shared_kernel::UseCaseError;

const MAX_LENGTH: usize = 254;

#[derive(Clone, PartialEq, Eq)]
pub struct Email(String);

impl Email {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        let address = value.trim();
        if is_valid(address) {
            Ok(Self(address.to_string()))
        } else {
            Err(UseCaseError::validation(
                "email",
                "Informe um e-mail válido, como nome@exemplo.com.",
            ))
        }
    }

    pub fn restore(address: String) -> Self {
        Self(address)
    }

    pub fn address(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Email {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Email(..)")
    }
}

fn is_valid(address: &str) -> bool {
    let Some((local, domain)) = address.rsplit_once('@') else {
        return false;
    };
    address.len() <= MAX_LENGTH
        && local.split('.').all(|atom| {
            !atom.is_empty()
                && atom
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+/=?^_`{|}~-".contains(&b))
        })
        && domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_addresses_are_kept_as_typed_and_others_return_422_on_email() {
        assert_eq!(
            Email::parse(" Ana.Silva+x@Example.com ").unwrap().address(),
            "Ana.Silva+x@Example.com"
        );
        let long = format!("{}@example.com", "a".repeat(250));
        for value in [
            "",
            "ana",
            "@example.com",
            "ana@",
            "ana@example",
            "ana@example..com",
            "ana@-example.com",
            "ana..silva@example.com",
            "ana silva@example.com",
            "ana\r\nBcc: x@example.com",
            "Ana <ana@example.com>",
            &long,
        ] {
            let error = Email::parse(value).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("email"), "{value:?}");
        }
    }
}
