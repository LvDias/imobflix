use shared_kernel::UseCaseError;

pub const NAME_MAX: usize = 60;
pub const DESCRIPTION_MAX: usize = 200;
pub const NOTE_MAX: usize = 2_000;
pub const EXTERNAL_REFERENCE_MAX: usize = 100;

pub fn required(field: &str, value: &str, max: usize) -> Result<String, UseCaseError> {
    optional(field, Some(value), max)?
        .ok_or_else(|| UseCaseError::validation(field, "Preencha este campo."))
}

pub fn optional(
    field: &str,
    value: Option<&str>,
    max: usize,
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
    if value.chars().any(|c| c.is_control() && c != '\n') {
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
}
