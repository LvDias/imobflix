use std::fmt;

use shared_kernel::UseCaseError;

use super::text;

const MAX_LENGTH: usize = 40;
const VISIBLE: usize = 2;
const MIN_TO_SHOW_ANY: usize = 5;

#[derive(Clone, PartialEq, Eq)]
pub struct RegistryNumber(String);

impl RegistryNumber {
    pub fn parse(value: Option<String>) -> Result<Option<Self>, UseCaseError> {
        let Some(value) = text::line("registry_number", value, MAX_LENGTH)? else {
            return Ok(None);
        };
        if !value.contains(|character: char| character.is_ascii_digit()) {
            return Err(UseCaseError::validation(
                "registry_number",
                "Informe o número da matrícula.",
            ));
        }
        Ok(Some(Self(value)))
    }

    pub fn restore(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The same for "12.345" and "12345".
    pub fn search_key(&self) -> String {
        let counted = self
            .0
            .chars()
            .filter(|character| character.is_alphanumeric());
        counted.flat_map(char::to_uppercase).collect()
    }

    pub fn masked(&self) -> String {
        let counted = |text: &str| text.chars().filter(|one| one.is_alphanumeric()).count();
        let total = counted(&self.0);
        let shown = if total < MIN_TO_SHOW_ANY { 0 } else { VISIBLE };
        let mask = |(at, character): (usize, char)| {
            let is_hidden = character.is_alphanumeric() && counted(&self.0[at..]) > shown;
            if is_hidden { '•' } else { character }
        };
        self.0.char_indices().map(mask).collect()
    }
}

impl fmt::Debug for RegistryNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RegistryNumber(••)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: &str) -> RegistryNumber {
        RegistryNumber::parse(Some(value.into())).unwrap().unwrap()
    }

    #[test]
    fn punctuation_does_not_make_another_number() {
        assert_eq!(number(" 12.345-a ").as_str(), "12.345-a");
        assert_eq!(number("12.345-a").search_key(), "12345A");
        assert_ne!(number("12345").search_key(), number("12346").search_key());
        assert_eq!(RegistryNumber::parse(Some("  ".into())).unwrap(), None);
        assert_eq!(RegistryNumber::parse(None).unwrap(), None);
        for refused in ["sem número", &"1".repeat(41)] {
            assert!(RegistryNumber::parse(Some(refused.into())).is_err());
        }
    }

    #[test]
    fn the_mask_shows_the_end_and_nothing_of_a_short_one() {
        for (value, masked) in [
            ("12.345", "••.•45"),
            ("123456", "••••56"),
            ("1.234", "•.•••"),
            ("7", "•"),
        ] {
            assert_eq!(number(value).masked(), masked);
        }
        assert!(!format!("{:?}", number("12.345")).contains("45"));
    }
}
