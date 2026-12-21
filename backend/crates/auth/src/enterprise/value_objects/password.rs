use std::collections::HashSet;
use std::fmt;
use std::sync::LazyLock;

use shared_kernel::UseCaseError;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

const MIN_CHARS: usize = 10;

static COMMON_PASSWORDS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    include_str!("../../../data/common-passwords.txt")
        .lines()
        .collect()
});

#[derive(Clone)]
pub struct Password(String);

impl Password {
    pub const MAX_CHARS: usize = 128;

    pub fn new(value: String) -> Result<Self, UseCaseError> {
        let chars = value.chars().count();
        let problem = if chars < MIN_CHARS {
            Some("Use pelo menos 10 caracteres.")
        } else if chars > Self::MAX_CHARS {
            Some("Use no máximo 128 caracteres.")
        } else if !value.chars().any(is_special) {
            Some("Inclua pelo menos um caractere especial, como ! @ # ?")
        } else if COMMON_PASSWORDS.contains(value.to_lowercase().as_str()) {
            Some("Esta senha é muito comum. Escolha outra.")
        } else {
            None
        };
        match problem {
            Some(message) => Err(UseCaseError::validation("password", message)),
            None => Ok(Self(value)),
        }
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password(..)")
    }
}

fn is_special(character: char) -> bool {
    let is_letter_mark_or_number = matches!(
        character.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Mark | GeneralCategoryGroup::Number
    );
    !is_letter_mark_or_number && !is_javascript_space(character)
}

fn is_javascript_space(character: char) -> bool {
    character == '\u{feff}' || (character != '\u{85}' && character.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(value: &str) -> String {
        let error = Password::new(value.into()).unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("password"));
        error.message
    }

    #[test]
    fn shared_cases_with_the_frontend() {
        for value in ["senhalonga1", "sénhalonga1", "senha longa 1"] {
            assert_eq!(
                problem(value),
                "Inclua pelo menos um caractere especial, como ! @ # ?",
                "{value}"
            );
        }
        assert!(Password::new("senhalonga1!".into()).is_ok());
    }

    #[test]
    fn combining_accents_other_digits_and_spaces_are_not_special() {
        for value in [
            "se\u{301}nhalonga1",
            "senhalonga٣",
            "senhalonga½",
            "senhalonga\u{a0}1",
            "senhalonga\u{feff}1",
        ] {
            assert!(Password::new(value.into()).is_err(), "{value:?}");
        }
        for value in ["senhalonga_1", "senhalonga€1", "senhalonga🏠1"] {
            assert!(Password::new(value.into()).is_ok(), "{value:?}");
        }
    }

    #[test]
    fn length_is_counted_in_characters_from_10_to_128() {
        assert_eq!(problem("éééééééé!"), "Use pelo menos 10 caracteres.");
        assert!(Password::new("ééééééééé!".into()).is_ok());
        assert!(Password::new(format!("{}!", "é".repeat(127))).is_ok());
        assert_eq!(
            problem(&format!("{}!", "é".repeat(128))),
            "Use no máximo 128 caracteres."
        );
    }

    #[test]
    fn common_passwords_are_refused_in_any_case() {
        for value in ["1234567890-", "Password1!", "Senha@1234", "BRASIL@2026"] {
            assert_eq!(
                problem(value),
                "Esta senha é muito comum. Escolha outra.",
                "{value}"
            );
        }
    }

    #[test]
    fn debug_hides_the_password() {
        let password = Password::new("senhalonga1!".into()).unwrap();
        assert!(!format!("{password:?}").contains("senha"));
    }
}
