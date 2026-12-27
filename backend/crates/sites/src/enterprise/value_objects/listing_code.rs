use super::text::hyphenated;

const PREFIX: &str = "im-";

pub fn code(number: i32) -> String {
    format!("IM-{number:04}")
}

/// Letters without accent, numbers and hyphens, with the code at the end.
pub fn slug(title: &str, code_number: i32) -> String {
    let words = hyphenated(title);
    let separator = if words.is_empty() { "" } else { "-" };
    format!(
        "{words}{separator}{}",
        code(code_number).to_ascii_lowercase()
    )
}

/// The number of the code at the end of an address or alone. The words before it are only for reading.
pub fn number_at_the_end(text: &str) -> Option<i32> {
    let text = text.to_ascii_lowercase();
    let start = text.rfind(PREFIX)?;
    let (words, code) = text.split_at(start);
    let digits = &code[PREFIX.len()..];
    if !(words.is_empty() || words.ends_with('-')) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|number| *number > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_code_at_the_end_finds_a_property() {
        for (text, number) in [
            ("IM-0042", Some(42)),
            ("im-42", Some(42)),
            ("casa-setor-exemplo-im-0042", Some(42)),
            ("casa-im-1-im-12345", Some(12_345)),
            ("", None),
            ("im-", None),
            ("im-0000", None),
            ("im-+42", None),
            ("im--42", None),
            ("im-0042-casa", None),
            ("jardim-0042", None),
            ("casa im-0042", None),
            ("im-99999999999", None),
            ("İm-0042", None),
        ] {
            assert_eq!(number_at_the_end(text), number, "{text}");
        }
    }
}
