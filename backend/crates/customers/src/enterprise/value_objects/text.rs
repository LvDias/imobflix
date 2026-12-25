use shared_kernel::{UseCaseError, pasted_line, without_invisible};

pub const SHORT: usize = 120;
pub const TITLE: usize = 200;
pub const LONG: usize = 2_000;
pub const POLICY_URL: usize = 500;
pub const MIN_YEAR: i32 = 1900;
/// The same as `Amount::MAX_CENTS` of finance.
pub const MAX_CENTS: i64 = 99_999_999_999;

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

pub fn cents(field: &str, value: Option<i64>) -> Result<Option<i64>, UseCaseError> {
    match value {
        Some(value) if value < 0 => Err(UseCaseError::validation(
            field,
            "Informe um valor igual ou maior que zero.",
        )),
        Some(value) if value > MAX_CENTS => Err(UseCaseError::validation(
            field,
            "Este valor passa do limite.",
        )),
        value => Ok(value),
    }
}

pub fn https_url(field: &str, value: Option<String>) -> Text {
    let Some(value) = key(field, value, LONG)? else {
        return Ok(None);
    };
    let host = value
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .filter(|host| {
            host.starts_with(|c: char| c.is_alphanumeric()) && !host.contains(['@', '\\'])
        });
    if host.is_none() || value.contains(char::is_whitespace) {
        return Err(UseCaseError::validation(
            field,
            "Use um link que comece com https://.",
        ));
    }
    Ok(Some(value))
}

pub fn policy_url(value: Option<String>) -> Text {
    let field = "policy_url";
    let url = key(field, https_url(field, value)?, POLICY_URL)?;
    if url
        .as_ref()
        .is_some_and(|url| url.contains(['"', '\'', '<', '>']))
    {
        return Err(UseCaseError::validation(
            field,
            "Use um link sem aspas nem os sinais < e >.",
        ));
    }
    Ok(url)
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

    fn some(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    fn field_of<T>(result: Result<T, UseCaseError>) -> Option<String> {
        result.err().and_then(|error| error.body().error.field)
    }

    #[test]
    fn text_is_trimmed_limited_and_free_of_control_characters() {
        assert_eq!(line("name", some("  Ação "), 4).unwrap(), some("Ação"));
        assert_eq!(line("name", some("   "), 3).unwrap(), None);
        assert_eq!(paragraph("notes", some("a\nb"), 3).unwrap(), some("a\nb"));
        assert_eq!(field_of(line("name", some("Anas"), 3)), some("name"));
        assert_eq!(field_of(line("name", some("a\nb"), 3)), some("name"));
        assert_eq!(line("name", some("a\tb"), 3).unwrap(), some("a b"));
        assert_eq!(line("name", some("a\u{200b}b"), 2).unwrap(), some("ab"));
        assert_eq!(line("name", some("\u{200b}"), 2).unwrap(), None);
        assert_eq!(
            paragraph("notes", some("a\u{feff}b"), 2).unwrap(),
            some("ab")
        );
        assert_eq!(
            field_of(key("reference", some("a\tb"), 3)),
            some("reference")
        );
        assert_eq!(field_of(zip_code(some("74000\t000"))), some("zip_code"));
        assert_eq!(paragraph("notes", some("a\tb"), 3).unwrap(), some("a\tb"));
        assert_eq!(field_of(paragraph("notes", some("a\0b"), 3)), some("notes"));
        assert_eq!(field_of(required("name", " ".into(), 3, "x")), some("name"));
    }

    #[test]
    fn only_https_addresses_are_links() {
        let url = "https://exemplo.com.br/contrato?id=7#p1";
        assert_eq!(https_url("url", some(url)).unwrap(), some(url));
        assert_eq!(https_url("url", some(" ")).unwrap(), None);
        for value in [
            "http://exemplo.com",
            "javascript:alert(1)",
            "exemplo.com",
            "https://",
            "https:///contrato",
            "https://exemplo.com/a b",
            "https://banco.com@exemplo.com",
            "https://exemplo.com\\@banco.com",
        ] {
            assert_eq!(field_of(https_url("url", some(value))), some("url"));
        }
        let long = format!("https://exemplo.com/{}", "a".repeat(LONG));
        assert_eq!(field_of(https_url("url", some(&long))), some("url"));
    }

    #[test]
    fn states_zip_codes_and_amounts_are_checked() {
        assert_eq!(state(some("go")).unwrap(), some("GO"));
        assert_eq!(field_of(state(some("XX"))), some("state"));
        assert_eq!(zip_code(some("74000-000")).unwrap(), some("74000000"));
        for value in ["7400000", "740000000", "7400000a"] {
            assert_eq!(field_of(zip_code(some(value))), some("zip_code"));
        }
        assert_eq!(cents("value_cents", Some(0)).unwrap(), Some(0));
        assert_eq!(
            field_of(cents("value_cents", Some(-1))),
            some("value_cents")
        );
        assert_eq!(MAX_CENTS, 99_999_999_999);
        let most = Some(MAX_CENTS);
        assert_eq!(cents("value_cents", most).unwrap(), most);
        for value in [MAX_CENTS + 1, i64::MAX] {
            let refused = cents("value_cents", Some(value));
            assert_eq!(field_of(refused), some("value_cents"));
        }
    }
}
