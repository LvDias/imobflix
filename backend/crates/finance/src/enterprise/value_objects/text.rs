use shared_kernel::{UseCaseError, pasted_line, without_invisible};

pub const NAME_MAX: usize = 60;
pub const DESCRIPTION_MAX: usize = 200;
const NOTE_MAX: usize = 2_000;
const EXTERNAL_REFERENCE_MAX: usize = 100;

pub fn required(field: &str, value: &str, max: usize) -> Result<String, UseCaseError> {
    optional(field, Some(value), max)?
        .ok_or_else(|| UseCaseError::validation(field, "Preencha este campo."))
}

pub fn optional(
    field: &str,
    value: Option<&str>,
    max: usize,
) -> Result<Option<String>, UseCaseError> {
    let value = value.map(pasted_line);
    text(field, value.as_deref(), max, |c| c == '\n')
}

pub fn note(value: Option<&str>) -> Result<Option<String>, UseCaseError> {
    let value = value.map(without_invisible);
    text("note", value.as_deref(), NOTE_MAX, |c| {
        matches!(c, '\n' | '\t')
    })
}

/// The key of the record in another system: nothing inside it is changed.
pub fn external_reference(value: Option<&str>) -> Result<Option<String>, UseCaseError> {
    let field = "external_reference";
    text(field, value, EXTERNAL_REFERENCE_MAX, |c| c == '\n')
}

fn text(
    field: &str,
    value: Option<&str>,
    max: usize,
    allowed_control: fn(char) -> bool,
) -> Result<Option<String>, UseCaseError> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > max {
        return Err(UseCaseError::validation(
            field,
            &format!("Use até {max} caracteres."),
        ));
    }
    if value.chars().any(|c| c.is_control() && !allowed_control(c)) {
        return Err(UseCaseError::validation(
            field,
            "Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.",
        ));
    }
    Ok(Some(value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_treats_blank_as_missing() {
        assert_eq!(required("name", " Água ", 4).unwrap(), "Água");
        assert_eq!(optional("note", Some("  "), 4).unwrap(), None);
        assert_eq!(optional("note", None, 4).unwrap(), None);
        assert_eq!(
            optional("note", Some("a\nb"), 4).unwrap().as_deref(),
            Some("a\nb")
        );
    }

    #[test]
    fn refuses_blank_long_and_control_characters_on_the_field() {
        for value in ["", " ", "cinco", "a\0b"] {
            let error = required("name", value, 4).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("name"));
        }
    }

    #[test]
    fn a_pasted_tab_becomes_a_space_stays_in_a_note_and_is_refused_in_a_reference() {
        let some = |value: &str| Some(value.to_string());
        assert_eq!(required("name", "a\tb", 3).unwrap(), "a b");
        assert_eq!(note(Some("a\tb\nc")).unwrap(), some("a\tb\nc"));
        assert!(note(Some("a\0b")).is_err());
        assert_eq!(required("name", "a\u{200b}b", 2).unwrap(), "ab");
        assert!(required("name", "\u{200b}", 2).is_err());
        assert_eq!(note(Some("a\u{feff}b")).unwrap(), some("ab"));
        let key = "a\u{200b}b";
        assert_eq!(external_reference(Some(key)).unwrap(), some(key));
        assert!(external_reference(Some("a\tb")).is_err());
        assert_eq!(external_reference(Some(" a b ")).unwrap(), some("a b"));
    }
}
