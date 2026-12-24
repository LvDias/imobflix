use shared_kernel::{Document, DocumentType};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

const CNPJ_GROUPS: [usize; 5] = [2, 3, 3, 4, 2];

#[derive(Clone, Copy)]
struct Sign {
    start: usize,
    end: usize,
    value: char,
    is_joined: bool,
    after_space: bool,
}

pub fn hide_numbers(text: &str) -> String {
    let runs = runs(text);
    let mut hidden = String::with_capacity(text.len());
    let mut copied = 0;
    for signs in runs {
        let mut index = 0;
        while index < signs.len() {
            let Some((length, label)) = document_at(&signs, index) else {
                index += 1;
                continue;
            };
            hidden.push_str(&text[copied..signs[index].start]);
            hidden.push_str(label);
            index += length;
            copied = signs[index - 1].end;
        }
    }
    hidden.push_str(&text[copied..]);
    hidden
}

fn runs(text: &str) -> Vec<Vec<Sign>> {
    let mut runs = vec![Vec::new()];
    let mut is_joined = false;
    let mut after_space = false;
    for (start, value) in text.char_indices() {
        if let Some(value) = letter_or_digit(value) {
            let end = start + text[start..].chars().next().map_or(0, char::len_utf8);
            if let Some(run) = runs.last_mut() {
                run.push(Sign {
                    start,
                    end,
                    value,
                    is_joined,
                    after_space,
                });
            }
            (is_joined, after_space) = (true, false);
        } else if is_separator(value) || (value == '(' && is_joined) {
            is_joined = false;
            after_space |= value.is_whitespace();
        } else {
            runs.push(Vec::new());
            (is_joined, after_space) = (false, false);
        }
    }
    runs
}

fn letter_or_digit(value: char) -> Option<char> {
    let plain = match value {
        '\u{ff10}'..='\u{ff19}' => char::from_digit(u32::from(value) - 0xff10, 10)?,
        value => value,
    };
    plain
        .is_ascii_alphanumeric()
        .then(|| plain.to_ascii_uppercase())
}

fn is_separator(value: char) -> bool {
    value.is_whitespace()
        || matches!(
            value,
            '.' | ','
                | '/'
                | '．'
                | '／'
                | '\\'
                | '*'
                | '_'
                | '~'
                | '`'
                | '|'
                | '#'
                | '·'
                | '•'
                | '−'
        )
        || matches!(
            value.general_category_group(),
            GeneralCategoryGroup::Other | GeneralCategoryGroup::Mark
        )
        || value.general_category() == unicode_properties::GeneralCategory::DashPunctuation
}

fn document_at(signs: &[Sign], index: usize) -> Option<(usize, &'static str)> {
    [
        (DocumentType::Cnpj, 14, "[CNPJ oculto]"),
        (DocumentType::Cpf, 11, "[CPF oculto]"),
    ]
    .into_iter()
    .find(|(document_type, length, _)| is_document(signs, index, *document_type, *length))
    .map(|(_, length, label)| (length, label))
}

fn is_document(signs: &[Sign], index: usize, document_type: DocumentType, length: usize) -> bool {
    let Some(window) = signs.get(index..index + length) else {
        return false;
    };
    let only_digits = window.iter().all(|sign| sign.value.is_ascii_digit());
    let touches = |other: char| !only_digits || other.is_ascii_digit();
    let starts_inside = window[0].is_joined && index > 0 && touches(signs[index - 1].value);
    let ends_inside = signs
        .get(index + length)
        .is_some_and(|next| next.is_joined && touches(next.value));
    let number: String = window.iter().map(|sign| sign.value).collect();
    !starts_inside
        && !ends_inside
        && (only_digits || is_written_as_a_cnpj(window))
        && Document::parse(document_type, &number).is_ok()
}

fn is_written_as_a_cnpj(window: &[Sign]) -> bool {
    if !window[1..].iter().any(|sign| sign.after_space) {
        return window.iter().any(|sign| sign.value.is_ascii_digit());
    }
    let mut groups: Vec<usize> = Vec::new();
    for (position, sign) in window.iter().enumerate() {
        match groups.last_mut() {
            Some(group) if sign.is_joined && position > 0 => *group += 1,
            _ => groups.push(1),
        }
    }
    groups == CNPJ_GROUPS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_cpf_is_hidden_however_it_is_written() {
        for written in [
            "52998224725",
            "529.982.247-25",
            "529 982 247 25",
            "529.982.\n247-25",
            "**529**.982.247-25",
            "5 2 9 9 8 2 2 4 7 2 5",
            "529\u{200b}982\u{00ad}247\u{2060}25",
            "529–982–247—25",
            "529982247\u{ff12}\u{ff15}",
            "529．982．247－25",
            "529,982,247-25",
            "529.982.247(25",
            "_529_982_247_25_",
        ] {
            let hidden = hide_numbers(&format!("CPF {written}, confira"));
            assert!(hidden.contains("[CPF oculto]"), "{written}: {hidden}");
            assert!(!hidden.contains("529"), "{written}: {hidden}");
            assert!(hidden.starts_with("CPF ") && hidden.ends_with(", confira"));
        }
        assert_eq!(hide_numbers("CPF52998224725"), "CPF[CPF oculto]");
        assert_eq!(
            hide_numbers("casa 12 529.982.247-25 e 111.444.777-35."),
            "casa 12 [CPF oculto] e [CPF oculto]."
        );
    }

    #[test]
    fn a_valid_cnpj_is_hidden_with_digits_or_letters() {
        for written in [
            "11222333000181",
            "11.222.333/0001-81",
            "11 222 333 0001 81",
            "12ABC34501DE35",
            "12.ABC.345/01DE-35",
            "12.abc.345/01de-35",
            "12 ABC 345 01DE 35",
            "12.ABC.345/\n01DE-35",
        ] {
            assert_eq!(
                hide_numbers(&format!("CNPJ: {written}.")),
                "CNPJ: [CNPJ oculto].",
                "{written}"
            );
        }
    }

    #[test]
    fn other_numbers_and_words_stay() {
        for text in [
            "",
            "Ligar às 10:30 do dia 23/12/2026",
            "R$ 1.234.567,89 em 48 parcelas",
            "529.982.247-26",
            "000.000.000-00",
            "protocolo 9529982247259",
            "Rua das Flores 10, apartamento 45",
            "visita na casa 12 com a Ana às 9h",
            "olá 👋 mundo",
            "Ligar no (52) 99822-4725",
        ] {
            assert_eq!(hide_numbers(text), text);
        }
    }
}
