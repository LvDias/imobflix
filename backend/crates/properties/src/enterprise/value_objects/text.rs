use shared_kernel::UseCaseError;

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
    text(field, value, max, |_| false)
}

pub fn paragraph(field: &str, value: Option<String>, max: usize) -> Text {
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
    let value = line("state", value, SHORT)?.map(|value| value.to_uppercase());
    match value {
        Some(state) if !STATES.contains(&state.as_str()) => Err(UseCaseError::validation(
            "state",
            "Escolha um estado da lista.",
        )),
        value => Ok(value),
    }
}

pub fn zip_code(value: Option<String>) -> Text {
    let Some(value) = line("zip_code", value, SHORT)? else {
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
