use shared_kernel::{UseCaseError, pasted_line, without_invisible};

pub const SHORT: usize = 120;
pub const TITLE: usize = 200;
pub const NUMBER: usize = 20;
pub const COMPLEMENT: usize = 100;
pub const BLOCK: usize = 50;
pub const UNIT: usize = 50;

const STATES: [&str; 27] = [
    "AC", "AL", "AM", "AP", "BA", "CE", "DF", "ES", "GO", "MA", "MG", "MS", "MT", "PA", "PB", "PE",
    "PI", "PR", "RJ", "RN", "RO", "RR", "RS", "SC", "SE", "SP", "TO",
];

type Text = Result<Option<String>, UseCaseError>;

pub fn line(field: &str, value: Option<String>, max: usize) -> Text {
    key(field, value.as_deref().map(pasted_line), max)
}

/// For what is compared or kept as a key: an address, a number, a reference. Nothing inside it is changed.
pub fn key(field: &str, value: Option<String>, max: usize) -> Text {
    text(field, value, max, |_| false)
}

pub fn paragraph(field: &str, value: Option<String>, max: usize) -> Text {
    let value = value.as_deref().map(without_invisible);
    text(field, value, max, |c| matches!(c, '\n' | '\r' | '\t'))
}

pub fn required(
    field: &str,
    value: String,
    max: usize,
    message: &str,
) -> Result<String, UseCaseError> {
    line(field, Some(value), max)?.ok_or_else(|| UseCaseError::validation(field, message))
}

pub fn state(value: Option<String>) -> Text {
    let value = key("state", value, SHORT)?.map(|value| value.to_uppercase());
    match value {
        Some(state) if !STATES.contains(&state.as_str()) => Err(UseCaseError::validation(
            "state",
            "Escolha um estado da lista.",
        )),
        value => Ok(value),
    }
}

pub fn zip_code(value: Option<String>) -> Text {
    let Some(value) = key("zip_code", value, SHORT)? else {
        return Ok(None);
    };
    let digits: String = value
        .chars()
        .filter(|c| !matches!(c, '-' | '.' | ' '))
        .collect();
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(UseCaseError::validation(
            "zip_code",
            "CEP inválido. Informe os 8 números.",
        ));
    }
    Ok(Some(digits))
}

fn text(field: &str, value: Option<String>, max: usize, allowed_control: fn(char) -> bool) -> Text {
    let Some(value) = value else { return Ok(None) };
    let value = value.trim();
    if value.chars().any(|c| c.is_control() && !allowed_control(c)) {
        return Err(UseCaseError::validation(
            field,
            "Este texto trouxe um caractere invisível, comum ao copiar e colar. Apague e digite de novo.",
        ));
    }
    if value.chars().count() > max {
        return Err(UseCaseError::validation(
            field,
            &format!("Use no máximo {max} caracteres."),
        ));
    }
    Ok((!value.is_empty()).then(|| value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_tab_becomes_a_space_and_is_refused_in_a_key() {
        let some = |value: &str| Some(value.to_string());
        assert_eq!(line("title", some("a\tb"), 3).unwrap(), some("a b"));
        assert_eq!(line("title", some("a\u{200b}b"), 2).unwrap(), some("ab"));
        assert_eq!(
            paragraph("notes", some("a\u{feff}b"), 2).unwrap(),
            some("ab")
        );
        assert_eq!(paragraph("notes", some("a\tb"), 3).unwrap(), some("a\tb"));
        assert!(line("title", some("a\0b"), 3).is_err());
        assert!(key("registry_number", some("1\t2"), 3).is_err());
        assert!(zip_code(some("74000\t000")).is_err());
    }
}
