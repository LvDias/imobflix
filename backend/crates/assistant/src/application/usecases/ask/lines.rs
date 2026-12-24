/// The text of a reply while it arrives, shown only by whole lines.
#[derive(Default)]
pub struct Lines {
    text: String,
    shown: usize,
}

impl Lines {
    pub fn push(&mut self, piece: &str) -> Option<&str> {
        self.text.push_str(piece);
        let waiting = &self.text[self.shown..];
        let breaks = waiting.match_indices('\n').map(|(at, _)| at + 1);
        let end = breaks
            .filter(|end| !may_split_a_number(&waiting[..*end], &waiting[*end..]))
            .last()?;
        let from = self.shown;
        self.shown += end;
        Some(&self.text[from..self.shown])
    }

    pub fn shown(&self) -> &str {
        &self.text[..self.shown]
    }
}

/// A line that ends in a digit waits until the next one is known to begin with something else.
fn may_split_a_number(before: &str, after: &str) -> bool {
    let sign = |value: &char| value.is_alphanumeric();
    let is_digit = |value: char| value.is_numeric();
    before.chars().rev().find(sign).is_some_and(is_digit)
        && after.chars().find(sign).is_none_or(is_digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_lines_that_cannot_split_a_number_are_shown() {
        let mut lines = Lines::default();
        for (piece, shown) in [
            ("Achei ", None),
            ("dois:\nAna", Some("Achei dois:\n")),
            (" 529.982.\n", None),
            ("\n", None),
            ("247-25\n", None),
            (
                "| Bia | 3 |\n- Caio",
                Some("Ana 529.982.\n\n247-25\n| Bia | 3 |\n"),
            ),
            (" fim", None),
        ] {
            assert_eq!(lines.push(piece), shown, "{piece}");
        }
        assert!(lines.shown().ends_with("| 3 |\n"));
    }
}
