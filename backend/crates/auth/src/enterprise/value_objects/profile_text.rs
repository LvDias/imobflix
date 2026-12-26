use std::collections::HashSet;

use shared_kernel::{UseCaseError, pasted_line, without_invisible};

const MAX_LIST_ITEMS: usize = 50;
const MAX_LIST_ITEM_LENGTH: usize = 60;
const MAX_URL_LENGTH: usize = 300;
const LANDLINE_DIGITS: usize = 10;
const MOBILE_DIGITS: usize = 11;
const COUNTRY_CODE: &str = "55";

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

pub fn code(field: &str, value: Option<String>, max: usize, message: &str) -> Text {
    let value = key(field, value, max)?.map(|value| value.to_uppercase());
    match &value {
        Some(code)
            if !code.bytes().any(|b| b.is_ascii_digit())
                || !code
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " -./".contains(c)) =>
        {
            Err(UseCaseError::validation(field, message))
        }
        _ => Ok(value),
    }
}

pub fn list(field: &str, values: Vec<String>) -> Result<Vec<String>, UseCaseError> {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    for value in values {
        let Some(value) = line(field, Some(value), MAX_LIST_ITEM_LENGTH)? else {
            continue;
        };
        if seen.insert(value.to_lowercase()) {
            kept.push(value);
            kept = at_most(field, kept, MAX_LIST_ITEMS)?;
        }
    }
    Ok(kept)
}

pub fn at_most<T>(field: &str, items: Vec<T>, max: usize) -> Result<Vec<T>, UseCaseError> {
    if items.len() > max {
        return Err(UseCaseError::validation(
            field,
            &format!("Adicione no máximo {max} itens."),
        ));
    }
    Ok(items)
}

pub fn state(value: Option<String>) -> Text {
    let value = key("state", value, MAX_LIST_ITEM_LENGTH)?.map(|value| value.to_uppercase());
    match value {
        Some(state) if !STATES.contains(&state.as_str()) => Err(UseCaseError::validation(
            "state",
            "Escolha um estado da lista.",
        )),
        value => Ok(value),
    }
}

pub fn zip_code(value: Option<String>) -> Text {
    let Some(value) = key("zip_code", value, MAX_LIST_ITEM_LENGTH)? else {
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

pub fn contact_phone(field: &str, value: String) -> Text {
    let Some(value) = key(field, Some(value), MAX_LIST_ITEM_LENGTH)? else {
        return Ok(None);
    };
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    let national = match digits.len() {
        LANDLINE_DIGITS | MOBILE_DIGITS if !value.starts_with('+') => Some(digits.as_str()),
        _ => digits
            .strip_prefix(COUNTRY_CODE)
            .filter(|national| matches!(national.len(), LANDLINE_DIGITS | MOBILE_DIGITS)),
    };
    match national {
        Some(national)
            if !national.starts_with('0')
                && value
                    .chars()
                    .all(|c| c.is_ascii_digit() || "+ -.()".contains(c)) =>
        {
            Ok(Some(format!("+{COUNTRY_CODE}{national}")))
        }
        _ => Err(UseCaseError::validation(
            field,
            "Informe um telefone do Brasil com DDD.",
        )),
    }
}

pub fn website(field: &str, value: Option<String>) -> Text {
    let Some(value) = key(field, value, MAX_URL_LENGTH)? else {
        return Ok(None);
    };
    let (scheme, rest) = match value.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("https".to_string(), value.as_str()),
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let labels: Vec<&str> = host.split('.').collect();
    let valid_host = labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        });
    if !matches!(scheme.as_str(), "http" | "https")
        || !valid_host
        || rest
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '<' | '>' | '\\'))
    {
        return Err(UseCaseError::validation(
            field,
            "Informe um endereço válido, como www.exemplo.com.br.",
        ));
    }
    Ok(Some(format!("{scheme}://{rest}")))
}

pub fn social_address(field: &str, value: String) -> Text {
    if value.contains([':', '/']) {
        return website(field, Some(value));
    }
    let value = key(field, Some(value), MAX_LIST_ITEM_LENGTH)?;
    match value {
        Some(handle) if handle.contains(char::is_whitespace) => Err(UseCaseError::validation(
            field,
            "Informe o endereço ou o nome do perfil, sem espaços.",
        )),
        value => Ok(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    fn assert_refused(result: Text, field: &str) {
        let error = result.unwrap_err();
        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(error.body().error.field.as_deref(), Some(field));
    }

    #[test]
    fn text_is_trimmed_limited_and_free_of_control_characters() {
        assert_eq!(line("name", some("  Ana  "), 3).unwrap(), some("Ana"));
        assert_eq!(line("name", some("   "), 3).unwrap(), None);
        assert_eq!(line("name", None, 3).unwrap(), None);
        assert_eq!(line("name", some("ção"), 3).unwrap(), some("ção"));
        assert_refused(line("name", some("Anas"), 3), "name");
        assert_refused(line("name", some("A\0a"), 3), "name");
        assert_refused(line("name", some("A\na"), 3), "name");
        assert_eq!(line("name", some("A\ta"), 3).unwrap(), some("A a"));
        assert_eq!(line("name", some("A\u{200b}a"), 2).unwrap(), some("Aa"));
        assert_eq!(paragraph("text", some("A\na"), 3).unwrap(), some("A\na"));
        assert_refused(paragraph("text", some("A\0a"), 3), "text");
    }

    #[test]
    fn codes_accept_letters_and_need_a_digit() {
        for (value, expected) in [("e-123", "E-123"), (" 12.345-f ", "12.345-F")] {
            assert_eq!(
                code("number", some(value), 20, "x").unwrap(),
                some(expected)
            );
        }
        for value in ["abc", "12;34", "12\t34", "١٢٣", "123456789012345678901"] {
            assert_refused(code("number", some(value), 20, "x"), "number");
        }
    }

    #[test]
    fn lists_drop_blank_and_repeated_items_and_have_a_ceiling() {
        let values = ["Goiânia", " goiânia ", "", "Trindade"].map(String::from);
        assert_eq!(
            list("cities", values.to_vec()).unwrap(),
            ["Goiânia", "Trindade"]
        );
        let many = |count: usize| (0..count).map(|n| format!("Cidade {n}")).collect();
        assert_eq!(list("cities", many(50)).unwrap().len(), 50);
        assert!(list("cities", many(51)).is_err());
        assert!(list("cities", vec!["a".repeat(61)]).is_err());
    }

    #[test]
    fn a_huge_list_is_answered_without_comparing_every_pair() {
        let distinct = (0..100_000).map(|n| format!("Cidade {n}")).collect();
        assert!(list("cities", distinct).is_err());
        let repeated = vec!["Goiânia".to_string(); 100_000];
        assert_eq!(list("cities", repeated).unwrap(), ["Goiânia"]);
    }

    #[test]
    fn states_and_zip_codes_are_brazilian() {
        assert_eq!(state(some("go")).unwrap(), some("GO"));
        assert_refused(state(some("XX")), "state");
        assert_eq!(zip_code(some("74000-000")).unwrap(), some("74000000"));
        for value in ["7400000", "740000000", "7400000a", "+7400000"] {
            assert_refused(zip_code(some(value)), "zip_code");
        }
    }

    #[test]
    fn contact_phones_may_be_landlines() {
        for (value, expected) in [
            ("(62) 3200-0000", "+556232000000"),
            ("62 90000-0000", "+5562900000000"),
            ("+55 62 3200-0000", "+556232000000"),
            ("5562900000000", "+5562900000000"),
            ("(55) 3200-0000", "+555532000000"),
        ] {
            assert_eq!(
                contact_phone("phones[0]", value.into()).unwrap(),
                some(expected)
            );
        }
        for value in [
            "3200-0000",
            "+1 202 555 0100",
            "062 3200-0000",
            "62 3200-0000 r. 1",
            "abc",
            "62\t3200-0000",
        ] {
            assert_refused(contact_phone("phones[0]", value.into()), "phones[0]");
        }
    }

    #[test]
    fn web_addresses_get_https_and_never_another_scheme() {
        for (value, expected) in [
            ("www.exemplo.com.br", "https://www.exemplo.com.br"),
            ("HTTP://exemplo.com/a?b=c", "http://exemplo.com/a?b=c"),
        ] {
            assert_eq!(website("website", some(value)).unwrap(), some(expected));
        }
        for value in [
            "javascript:alert(1)",
            "javascript://exemplo.com/%0aalert(1)",
            "data:text/html,x",
            "https://pessoa:senha@exemplo.com",
            "exemplo",
            "https://",
            "exemplo.com/a b",
            "exemplo.com/\"><script>",
        ] {
            assert_refused(website("website", some(value)), "website");
        }
        assert_eq!(
            social_address("a", "@corretora".into()).unwrap(),
            some("@corretora")
        );
        assert_eq!(
            social_address("a", "rede.example.com/ana".into()).unwrap(),
            some("https://rede.example.com/ana")
        );
        assert_refused(social_address("a", "javascript:alert(1)".into()), "a");
        assert_refused(social_address("a", "ana silva".into()), "a");
    }
}
