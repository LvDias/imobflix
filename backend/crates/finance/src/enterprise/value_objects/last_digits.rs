use std::fmt;

use shared_kernel::UseCaseError;

#[derive(Clone, PartialEq, Eq)]
pub struct LastDigits(String);

impl LastDigits {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        let value = value.trim();
        if value.len() != 4 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(UseCaseError::validation(
                "last_digits",
                "Informe só os 4 últimos dígitos.",
            ));
        }
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for LastDigits {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("LastDigits(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_exactly_four_digits() {
        assert_eq!(LastDigits::parse(" 0042 ").unwrap().as_str(), "0042");
        for value in ["", "123", "12345", "4111111111111111", "12a4", "１２３４"] {
            let error = LastDigits::parse(value).unwrap_err();
            assert!(value.is_empty() || !error.to_string().contains(value));
            assert_eq!(
                error.body().error.field.as_deref(),
                Some("last_digits"),
                "{value}"
            );
        }
    }
}
