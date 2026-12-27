use shared_kernel::{UseCaseError, pasted_line};

const MAX_HEADLINE: usize = 120;

pub fn headline(value: Option<String>) -> Result<Option<String>, UseCaseError> {
    let Some(value) = value else { return Ok(None) };
    let value = pasted_line(&value).trim().to_string();
    if value.chars().any(char::is_control) {
        return Err(UseCaseError::validation(
            "headline",
            "Escreva a frase em uma linha só.",
        ));
    }
    if value.chars().count() > MAX_HEADLINE {
        return Err(UseCaseError::validation(
            "headline",
            "Use no máximo 120 caracteres.",
        ));
    }
    Ok((!value.is_empty()).then_some(value))
}

/// Lower case letters without accent, numbers and hyphens: never one at the ends, nor two in a row.
pub fn hyphenated(text: &str) -> String {
    let mut words = String::new();
    for letter in text.chars().flat_map(char::to_lowercase) {
        let letter = match letter {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            letter => letter,
        };
        if letter.is_ascii_alphanumeric() {
            words.push(letter);
        } else if !words.is_empty() && !words.ends_with('-') {
            words.push('-');
        }
    }
    words.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_headline_is_one_line_of_up_to_120_characters() {
        let read = |text: &str| headline(Some(text.into()));
        assert_eq!(headline(None).unwrap(), None);
        assert_eq!(read("  \u{200b} ").unwrap(), None);
        let markup = " <b>Casas</b>\tem Goiânia ";
        assert_eq!(
            read(markup).unwrap().as_deref(),
            Some("<b>Casas</b> em Goiânia")
        );
        assert_eq!(
            read(&"é".repeat(120)).unwrap().unwrap().chars().count(),
            120
        );
        for refused in ["é".repeat(121), "uma\nduas".into(), "nulo\0aqui".into()] {
            let error = read(&refused).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("headline"));
        }
    }
}
