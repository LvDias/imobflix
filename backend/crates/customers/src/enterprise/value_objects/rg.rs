use std::fmt;

use shared_kernel::UseCaseError;

const MAX_LENGTH: usize = 20;

#[derive(Clone, PartialEq, Eq)]
pub struct Rg(String);

impl Rg {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        let number: String = value
            .chars()
            .filter(|c| !matches!(c, '.' | '-' | '/') && !c.is_whitespace())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if number.len() > MAX_LENGTH
            || !number.bytes().all(|b| b.is_ascii_alphanumeric())
            || !number.bytes().any(|b| b.is_ascii_digit())
        {
            return Err(UseCaseError::validation(
                "rg",
                "RG inválido. Confira os caracteres.",
            ));
        }
        Ok(Self(number))
    }

    pub fn restore(number: String) -> Self {
        Self(number)
    }

    pub fn number(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Rg {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Rg(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_are_dropped_and_other_text_returns_422_on_rg() {
        assert_eq!(Rg::parse("12.345.678-x").unwrap().number(), "12345678X");
        for value in ["", "SSP", "123;45", "123456789012345678901", "١٢٣"] {
            let error = Rg::parse(value).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("rg"), "{value:?}");
        }
        assert_eq!(format!("{:?}", Rg::parse("12345").unwrap()), "Rg(..)");
    }
}
