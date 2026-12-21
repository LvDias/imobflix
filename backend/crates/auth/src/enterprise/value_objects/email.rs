use std::fmt;

use shared_kernel::UseCaseError;

const MAX_LENGTH: usize = 254;
const MAX_LOCAL_LENGTH: usize = 64;
const MAX_LABEL_LENGTH: usize = 63;

#[derive(Clone, PartialEq, Eq)]
pub struct Email {
    address: String,
    normalized: String,
}

impl Email {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        let address = value.trim();
        normalize(address)
            .map(|normalized| Self {
                address: address.to_string(),
                normalized,
            })
            .ok_or_else(|| {
                UseCaseError::validation(
                    "email",
                    "Informe um e-mail válido, como nome@exemplo.com.",
                )
            })
    }

    pub fn restore(address: String, normalized: String) -> Self {
        Self {
            address,
            normalized,
        }
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn normalized(&self) -> &str {
        &self.normalized
    }
}

impl fmt::Debug for Email {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Email(..)")
    }
}

fn normalize(address: &str) -> Option<String> {
    let lower = address.to_ascii_lowercase();
    let (local, domain) = lower.rsplit_once('@')?;
    if lower.len() > MAX_LENGTH || !is_local_part(local) || !is_domain(domain) {
        return None;
    }
    if !matches!(domain, "gmail.com" | "googlemail.com") {
        return Some(lower);
    }
    let mailbox = local.split('+').next()?.replace('.', "");
    (!mailbox.is_empty()).then(|| format!("{mailbox}@gmail.com"))
}

fn is_local_part(local: &str) -> bool {
    local.len() <= MAX_LOCAL_LENGTH
        && local.split('.').all(|atom| {
            !atom.is_empty()
                && atom
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+/=?^_`{|}~-".contains(&b))
        })
}

fn is_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= MAX_LABEL_LENGTH
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && labels
            .last()
            .is_some_and(|label| label.bytes().any(|b| b.is_ascii_alphabetic()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_lowers_case_and_ignores_gmail_dots_and_suffix() {
        for (value, normalized) in [
            ("Ana.Silva+x@gmail.com", "anasilva@gmail.com"),
            ("anasilva@gmail.com", "anasilva@gmail.com"),
            (" ANASILVA@GoogleMail.com ", "anasilva@gmail.com"),
            ("Ana.Silva+x@Example.com", "ana.silva+x@example.com"),
        ] {
            assert_eq!(Email::parse(value).unwrap().normalized(), normalized);
        }
        assert_eq!(
            Email::parse(" Ana.Silva+x@gmail.com ").unwrap().address(),
            "Ana.Silva+x@gmail.com"
        );
    }

    #[test]
    fn invalid_addresses_return_422_on_email() {
        let long_local = format!("{}@example.com", "a".repeat(65));
        for value in [
            "",
            "ana",
            "@example.com",
            "ana@",
            "ana@example",
            "ana@example..com",
            "ana@-example.com",
            "ana@127.0.0.1",
            "ana..silva@example.com",
            ".ana@example.com",
            "ana silva@example.com",
            "ana@exa mple.com",
            "ana@b@example.com",
            "ana\r\nBcc: x@example.com",
            "+x@gmail.com",
            "Ana <ana@example.com>",
            &long_local,
        ] {
            let error = Email::parse(value).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("email"), "{value:?}");
        }
    }

    #[test]
    fn debug_hides_the_address() {
        let email = Email::parse("ana@example.com").unwrap();
        assert!(!format!("{email:?}").contains("ana"));
    }
}
