use std::collections::{BTreeMap, BTreeSet};

/// The ids between `{` and `}`, or `None` when a brace marks no card. What is between quotes is text, and has no brace.
/// The browser reads the rest of the formula: here nothing is calculated.
pub fn cited(text: &str) -> Option<BTreeSet<&str>> {
    let mut cited = BTreeSet::new();
    for (place, piece) in text.split('"').enumerate() {
        let is_text = place % 2 == 1;
        let mut rest = piece;
        while !is_text && let Some((before, after)) = rest.split_once('{') {
            let (id, next) = after.split_once('}')?;
            if before.contains('}') {
                return None;
            }
            cited.insert(id);
            rest = next;
        }
        if rest.contains(['{', '}']) {
            return None;
        }
    }
    Some(cited)
}

/// As the person sees it: a card counts as one character, whatever its id.
pub fn written_length(text: &str) -> usize {
    let mut is_in_a_card = false;
    let counted = text.chars().filter(|&character| {
        let counts = !is_in_a_card;
        is_in_a_card = character == '{' || is_in_a_card && character != '}';
        counts
    });
    counted.count()
}

pub type Citations<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// The way from a formula back to itself, with it in both ends.
pub fn circle<'a>(id: &'a str, citations: &Citations<'a>) -> Option<Vec<&'a str>> {
    way(id, id, citations, &mut BTreeSet::new())
}

fn way<'a>(
    from: &'a str,
    to: &str,
    citations: &Citations<'a>,
    seen: &mut BTreeSet<&'a str>,
) -> Option<Vec<&'a str>> {
    for &next in citations.get(from)? {
        if next == to {
            return Some(vec![from, next]);
        }
        if seen.insert(next)
            && let Some(mut path) = way(next, to, citations, seen)
        {
            path.insert(0, from);
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_cited_between_braces_and_never_between_quotes() {
        let ids = |text| cited(text).map(|ids| ids.into_iter().collect::<Vec<_>>());
        assert_eq!(ids("={b}-{a}*{b}"), Some(vec!["a", "b"]));
        assert_eq!(ids("=SE({a}=0; \"nada\"; {b})"), Some(vec!["a", "b"]));
        assert_eq!(ids("=1+1"), Some(vec![]));
        assert_eq!(ids("={}"), Some(vec![""]));
        for stray in [
            "={a", "=a}", "=}{a}", "={a}}", "=\"{a}\"", "=\"}\"", "={a}+\"{",
        ] {
            assert_eq!(ids(stray), None, "{stray}");
        }
    }

    #[test]
    fn a_card_counts_as_one_character() {
        assert_eq!(written_length("={a}+{long-id}"), 4);
        assert_eq!(written_length("={a}{b} é"), 5);
        assert_eq!(written_length(""), 0);
    }

    #[test]
    fn a_circle_is_told_by_its_way() {
        let citations = Citations::from([
            ("a", BTreeSet::from(["n", "b"])),
            ("b", BTreeSet::from(["n", "c"])),
            ("c", BTreeSet::from(["a"])),
            ("d", BTreeSet::from(["d"])),
            ("e", BTreeSet::from(["a", "n"])),
        ]);
        assert_eq!(circle("a", &citations), Some(vec!["a", "b", "c", "a"]));
        assert_eq!(circle("d", &citations), Some(vec!["d", "d"]));
        assert_eq!(circle("e", &citations), None);
        assert_eq!(circle("n", &citations), None);
    }
}
