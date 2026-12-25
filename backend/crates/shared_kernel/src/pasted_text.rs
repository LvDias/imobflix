/// Characters without width that come with a copied text: nobody sees them, and a search would not find the same name
/// without them. The joiner of the emojis (U+200D) is not one of them.
const WITHOUT_WIDTH: [char; 3] = ['\u{200b}', '\u{2060}', '\u{feff}'];

pub fn without_invisible(text: &str) -> String {
    text.replace(WITHOUT_WIDTH, "")
}

/// Two cells copied from a spreadsheet also come with a tab between them, which nobody sees in the field.
pub fn pasted_line(text: &str) -> String {
    without_invisible(text).replace('\t', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_has_no_width_leaves_a_pasted_text() {
        let family = "👩\u{200d}👧";
        let pasted = format!("\u{feff}Ana\u{200b}\tSou\u{2060}za {family}\n");
        assert_eq!(without_invisible(&pasted), format!("Ana\tSouza {family}\n"));
        assert_eq!(pasted_line(&pasted), format!("Ana Souza {family}\n"));
    }
}
