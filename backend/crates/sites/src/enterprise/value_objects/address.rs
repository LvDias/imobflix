use std::fmt;

use shared_kernel::UseCaseError;

use super::text::hyphenated;

const MIN: usize = 3;
const MAX: usize = 40;
const RESERVED: [&str; 17] = [
    "www",
    "api",
    "app",
    "admin",
    "suporte",
    "ajuda",
    "conta",
    "entrar",
    "imoveis",
    "corretor",
    "imobiliaria",
    "construtora",
    "lancamentos",
    "servicos",
    "anunciar",
    "blog",
    "mail",
];
/// Nobody else has a page that looks like ours.
const OUR_NAME: &str = "imobflix";
const MAX_SUGGESTIONS: usize = 9;

/// The part of the link that names the site. It is also valid as a label of a domain.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SiteAddress(String);

impl SiteAddress {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        let value = value.trim().to_ascii_lowercase();
        if (MIN..=MAX).contains(&value.len()) && follows_the_rule(&value) {
            Ok(Self(value))
        } else {
            Err(UseCaseError::validation(
                "address",
                "Use de 3 a 40 letras sem acento, números e hífen, com pelo menos uma letra, sem começar nem terminar com hífen.",
            ))
        }
    }

    pub fn restore(address: String) -> Self {
        Self(address)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_reserved(&self) -> bool {
        RESERVED.contains(&self.as_str()) || self.0.contains(OUR_NAME)
    }

    /// From the name of the broker, the best one first. The others have a number at the end.
    pub fn suggestions(name: &str) -> Vec<Self> {
        let words = hyphenated(name);
        let numbered = (1..=MAX_SUGGESTIONS).map(|number| {
            let end = match number {
                1 => String::new(),
                number => format!("-{number}"),
            };
            let kept = cut(&words, MAX - end.len());
            Self::parse(&format!("{kept}{end}"))
        });
        numbered
            .filter_map(Result::ok)
            .filter(|address| !address.is_reserved())
            .collect()
    }
}

impl fmt::Display for SiteAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn follows_the_rule(value: &str) -> bool {
    let is_word = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    value.split('-').all(is_word) && value.bytes().any(|byte| byte.is_ascii_lowercase())
}

/// Whole words while they fit. The first one is cut when it is too long alone.
fn cut(words: &str, max: usize) -> &str {
    if words.len() <= max {
        return words;
    }
    let end = words
        .match_indices('-')
        .map(|(position, _)| position)
        .take_while(|position| *position <= max)
        .last();
    &words[..end.unwrap_or(max)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_has_letters_numbers_and_single_hyphens() {
        let longest = "a".repeat(40);
        for (typed, kept) in [
            ("ana", "ana"),
            (" Ana-Exemplo ", "ana-exemplo"),
            ("a-1", "a-1"),
            ("3irmaos", "3irmaos"),
            (longest.as_str(), longest.as_str()),
        ] {
            assert_eq!(SiteAddress::parse(typed).unwrap().as_str(), kept);
        }
        for refused in [
            "",
            "an",
            &"a".repeat(41),
            "-ana",
            "ana-",
            "ana--exemplo",
            "xn--ana",
            "ana exemplo",
            "ana_exemplo",
            "ana.exemplo",
            "ana/exemplo",
            "joão",
            "123",
            "12-34",
            "ana%2f",
        ] {
            let error = SiteAddress::parse(refused).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("address"), "{refused:?}");
        }
    }

    #[test]
    fn a_suggestion_comes_from_the_name_and_follows_the_rule() {
        let first = |name: &str| {
            let first = SiteAddress::suggestions(name).into_iter().next();
            first.map(|address| address.0)
        };
        assert_eq!(first("Ana Exemplo").as_deref(), Some("ana-exemplo"));
        assert_eq!(
            first(" João & Flávia — Imóveis! ").as_deref(),
            Some("joao-flavia-imoveis")
        );
        assert_eq!(first("Blog").as_deref(), Some("blog-2"));
        assert_eq!(first("Li").as_deref(), Some("li-2"));
        assert_eq!(first("123"), None);
        assert_eq!(first("李"), None);

        let long = SiteAddress::suggestions(&"Maria ".repeat(12));
        assert_eq!(long.len(), 9);
        assert_eq!(long[0].as_str(), "maria-maria-maria-maria-maria-maria");
        assert_eq!(long[1].as_str(), "maria-maria-maria-maria-maria-maria-2");
        let single = SiteAddress::suggestions(&"a".repeat(60));
        assert_eq!(single[0].as_str().len(), 40);
        assert!(single[8].as_str().ends_with("a-9"));
    }
}
