use std::ops::Range;

use shared_kernel::{Document, DocumentType};

/// What a text for the site may have by mistake. The search may be wrong, so the person has the last word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finding {
    Phone,
    Email,
    Document,
    ZipCode,
    Street,
    StreetNumber,
    Price,
}

impl Finding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Phone => "telefone",
            Self::Email => "e-mail",
            Self::Document => "CPF ou CNPJ",
            Self::ZipCode => "CEP do imóvel",
            Self::Street => "rua do imóvel",
            Self::StreetNumber => "número do imóvel",
            Self::Price => "valor em R$",
        }
    }
}

/// The one of the property of the text.
#[derive(Debug, Clone, Copy, Default)]
pub struct OwnAddress<'a> {
    pub street: Option<&'a str>,
    pub street_number: Option<&'a str>,
    pub zip_code: Option<&'a str>,
}

const STREET_KINDS: [&str; 18] = [
    "rua", "r", "avenida", "av", "alameda", "al", "travessa", "tv", "rodovia", "rod", "estrada",
    "est", "praca", "pc", "viela", "largo", "via", "quadra",
];
const NUMBER_SIGNS: [&str; 5] = ["n", "no", "num", "numero", "nro"];
/// After a number, they say that it is an amount and not a door.
const UNITS: [&str; 13] = [
    "m",
    "m2",
    "metro",
    "metros",
    "km",
    "min",
    "minutos",
    "mil",
    "reais",
    "ha",
    "hectares",
    "alqueires",
    "anos",
];

/// Each one with the piece of the text that has it, as it was written: the person decides by looking at it.
pub fn findings<'a>(text: &'a str, own: OwnAddress<'_>) -> Vec<(Finding, &'a str)> {
    let numbers = numbers(text);
    let words = words(text);
    let mut documents = windows(&numbers, is_document);
    documents.extend(lettered_documents(text));
    let checks = [
        (Finding::Phone, numbers.iter().flat_map(phones).collect()),
        (Finding::Email, emails(text)),
        (Finding::Document, documents),
        (Finding::ZipCode, zip_codes(&numbers, own.zip_code)),
        (Finding::Street, streets(&words, own.street)),
        (
            Finding::StreetNumber,
            street_numbers(&words, own.street_number),
        ),
        (Finding::Price, prices(text)),
    ];
    let mut found = Vec::new();
    for (finding, spans) in checks {
        found.extend(joined(spans).into_iter().map(|span| {
            let opens = text[..span.start].ends_with(['(', '+']);
            (finding, &text[span.start - usize::from(opens)..span.end])
        }));
    }
    found
}

type Span = Range<usize>;

/// The ones that share a piece become one.
fn joined(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|span| span.start);
    let mut found: Vec<Span> = Vec::new();
    for span in spans {
        match found.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => found.push(span),
        }
    }
    found
}

/// A word without accents or capital letters, or a group of digits, and where it is in the text.
struct Piece {
    text: String,
    at: Span,
}

fn whole(pieces: &[Piece]) -> Span {
    match pieces {
        [first, .., last] => first.at.start..last.at.end,
        [only] => only.at.clone(),
        [] => 0..0,
    }
}

fn concat(pieces: &[Piece]) -> String {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

/// Digits with what people write between them: "(62) 99999-0000", "529.982.247-25".
struct Number {
    groups: Vec<Piece>,
    is_amount: bool,
    has_mark: bool,
}

fn numbers(text: &str) -> Vec<Number> {
    let is_part = |c: char| {
        c.is_ascii_digit() || matches!(c, ' ' | '.' | '-' | '/' | '(' | ')' | '+' | '\u{a0}')
    };
    let mut found = Vec::new();
    let mut start = 0;
    for run in text.split_inclusive(|c| !is_part(c)) {
        let groups = pieces(run, start, |c| c.is_ascii_digit().then_some(c));
        if !groups.is_empty() {
            found.push(Number {
                groups,
                is_amount: text[..start].ends_with('$'),
                has_mark: run
                    .trim_end_matches(|c| !is_part(c))
                    .trim()
                    .contains(['-', '(']),
            });
        }
        start += run.len();
    }
    found
}

/// The pieces of a text that starts at `start` of another one. `kept` changes a character, or ends the piece.
fn pieces(text: &str, start: usize, kept: impl Fn(char) -> Option<char>) -> Vec<Piece> {
    let mut found: Vec<Piece> = Vec::new();
    let mut is_inside = false;
    for (at, c) in text.char_indices() {
        let at = start + at..start + at + c.len_utf8();
        for c in c.to_lowercase() {
            let Some(c) = kept(c) else {
                is_inside = false;
                continue;
            };
            match found.last_mut().filter(|_| is_inside) {
                Some(piece) => {
                    piece.text.push(c);
                    piece.at.end = at.end;
                }
                None => found.push(Piece {
                    text: c.into(),
                    at: at.clone(),
                }),
            }
            is_inside = true;
        }
    }
    found
}

/// The digits of a CNPJ. Nothing that is looked for has more, so a longer sequence is never read.
const LONGEST: usize = 14;

impl Number {
    /// Every sequence of neighbours: other numbers may come right before or after.
    fn windows(&self) -> impl Iterator<Item = &[Piece]> {
        let count = self.groups.len();
        (0..count).flat_map(move |from| {
            (from + 1..=count.min(from + LONGEST)).map(move |to| &self.groups[from..to])
        })
    }
}

fn windows(numbers: &[Number], is_it: impl Fn(&[Piece]) -> bool) -> Vec<Span> {
    let windows = numbers.iter().flat_map(Number::windows);
    windows.filter(|window| is_it(window)).map(whole).collect()
}

fn phones(number: &Number) -> Vec<Span> {
    if number.is_amount {
        return Vec::new();
    }
    let groups = &number.groups;
    let is_marked = number.has_mark && (10..=13).contains(&concat(groups).len());
    if is_marked && !is_document(groups) && !are_years(groups) {
        return vec![whole(groups)];
    }
    let phones = number.windows().filter(|window| is_phone(window));
    phones.map(whole).collect()
}

fn is_phone(window: &[Piece]) -> bool {
    let digits = concat(window);
    let has_shape = match window {
        [_] => true,
        [.., before, last] => last.text.len() == 4 && matches!(before.text.len(), 4 | 5),
        [] => false,
    };
    let is_whole = match digits.len() {
        8 => matches!(digits.as_bytes(), [b'2'..=b'9', ..]),
        9 => digits.starts_with('9'),
        10..=13 => true,
        _ => false,
    };
    has_shape && is_whole && !is_document(window) && !are_years(window)
}

/// "2019-2024", or "2019 2020 2021".
fn are_years(window: &[Piece]) -> bool {
    let is_year = |group: &Piece| {
        group.text.len() == 4 && (group.text.starts_with("19") || group.text.starts_with("20"))
    };
    window.len() > 1 && window.iter().all(is_year)
}

/// By its check digits, or by the points and dashes of one that was mistyped.
fn is_document(window: &[Piece]) -> bool {
    let sizes: Vec<usize> = window.iter().map(|group| group.text.len()).collect();
    let digits = concat(window);
    match digits.len() {
        11 => sizes == [3, 3, 3, 2] || Document::parse(DocumentType::Cpf, &digits).is_ok(),
        14 => sizes == [2, 3, 3, 4, 2] || Document::parse(DocumentType::Cnpj, &digits).is_ok(),
        _ => false,
    }
}

/// What is between spaces, without the punctuation around it.
fn chunks(text: &str) -> impl Iterator<Item = (Span, &str)> {
    let mut start = 0;
    text.split_inclusive(char::is_whitespace).map(move |chunk| {
        let is_around = |c: char| !c.is_alphanumeric();
        let trimmed = chunk.trim_start_matches(is_around);
        let from = start + chunk.len() - trimmed.len();
        let trimmed = trimmed.trim_end_matches(is_around);
        start += chunk.len();
        (from..from + trimmed.len(), trimmed)
    })
}

fn lettered_documents(text: &str) -> Vec<Span> {
    let documents =
        chunks(text).filter(|(_, chunk)| Document::parse(DocumentType::Cnpj, chunk).is_ok());
    documents.map(|(at, _)| at).collect()
}

fn emails(text: &str) -> Vec<Span> {
    let emails = chunks(text).filter(|(_, chunk)| {
        chunk.split_once('@').is_some_and(|(name, place)| {
            name.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | '+'))
                && place.contains('.')
        })
    });
    emails.map(|(at, _)| at).collect()
}

fn zip_codes(numbers: &[Number], own: Option<&str>) -> Vec<Span> {
    let own = own.unwrap_or_default();
    windows(numbers, |window| !own.is_empty() && concat(window) == own)
}

fn are_the_same(there: &[Piece], own: &[Piece]) -> bool {
    let texts = |pieces: &[Piece]| pieces.iter().map(|p| p.text.clone()).collect::<Vec<_>>();
    texts(there) == texts(own)
}

fn streets(words: &[Piece], own: Option<&str>) -> Vec<Span> {
    let own = self::words(own.unwrap_or_default());
    let name = match own.split_first() {
        Some((kind, name)) if is_kind(kind) && !name.is_empty() => name,
        _ => &own,
    };
    if name.is_empty() {
        return Vec::new();
    }
    let name_text = concat(name);
    if name_text.chars().filter(|c| c.is_alphabetic()).count() >= 4 {
        let found = words.windows(name.len());
        return found
            .filter(|there| are_the_same(there, name))
            .map(whole)
            .collect();
    }
    // "Rua 12" and "T-63" are the whole address, and "12" alone says nothing.
    let found = words.windows(name.len() + 1).filter(|there| {
        there
            .split_first()
            .is_some_and(|(kind, rest)| is_kind(kind) && are_the_same(rest, name))
    });
    found.map(whole).collect()
}

fn is_kind(word: &Piece) -> bool {
    STREET_KINDS.contains(&word.text.as_str())
}

fn street_numbers(words: &[Piece], own: Option<&str>) -> Vec<Span> {
    let own = self::words(own.unwrap_or_default());
    let own_text = concat(&own);
    if !own_text.contains(|c: char| c.is_ascii_digit()) {
        return Vec::new();
    }
    let is_long = own_text.chars().count() >= 3;
    let is_in = |list: &[&str], at: Option<usize>| {
        let word = at.and_then(|at| words.get(at));
        word.is_some_and(|word| list.contains(&word.text.as_str()))
    };
    let found = words.windows(own.len()).enumerate().filter(|(at, there)| {
        let is_named = is_in(&NUMBER_SIGNS, at.checked_sub(1));
        are_the_same(there, &own) && (is_named || (is_long && !is_in(&UNITS, Some(at + own.len()))))
    });
    found.map(|(_, there)| whole(there)).collect()
}

fn prices(text: &str) -> Vec<Span> {
    let signs = text.match_indices('$').map(|(at, _)| at);
    let prices = signs.filter_map(|at| {
        let after = &text[at + 1..];
        let amount = after.trim_start();
        if !text[..at].ends_with(['R', 'r']) || !amount.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let is_out = |c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',');
        let digits =
            amount[..amount.find(is_out).unwrap_or(amount.len())].trim_end_matches(['.', ',']);
        Some(at - 1..text.len() - amount.len() + digits.len())
    });
    prices.collect()
}

/// Without accents, capital letters or punctuation.
fn words(text: &str) -> Vec<Piece> {
    pieces(text, 0, |c| Some(plain(c)).filter(|c| c.is_alphanumeric()))
}

fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'º' | '°' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '²' => '2',
        c => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: OwnAddress<'_> = OwnAddress {
        street: Some("Rua das Palmeiras Inventadas"),
        street_number: Some("1482"),
        zip_code: Some("74000123"),
    };

    fn kinds(text: &str, own: OwnAddress<'_>) -> Vec<Finding> {
        findings(text, own)
            .into_iter()
            .map(|(finding, _)| finding)
            .collect()
    }

    fn found(text: &str) -> Vec<Finding> {
        kinds(text, OWN)
    }

    #[test]
    fn a_common_text_has_nothing() {
        for text in [
            "Apartamento de 3 quartos, 2 suítes e 1 vaga, 120 m² de área privativa.",
            "Prédio de 2019, reformado em 2024. Entre 2019-2024 só um morador.",
            "Sobrados/casa 12, a 350.000 metros do centro. Lote de 1.350 m².",
            "Fica perto do parque, na região das palmeiras. Aceita 1 pet.",
            "Área de 12.500.000 m² e 25 alqueires, a 10 km da cidade.",
            "Quartos: 3 2 1. Medidas 10 x 25. Aberto 24/7.",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn a_phone_is_found_as_people_write_it() {
        for phone in [
            "62999990000",
            "(62) 99999-0000",
            "62 9 9999 0000",
            "62.99999.0000",
            "+55 62 99999-0000",
            "+5562999990000",
            "99999-0000",
            "3222-0000",
            "3 quartos 62 3222 0000",
        ] {
            assert_eq!(
                found(&format!("Ligue {phone}.")),
                [Finding::Phone],
                "{phone}"
            );
        }
    }

    #[test]
    fn a_document_is_found_right_or_mistyped() {
        for document in [
            "529.982.247-25",
            "52998224725",
            "529.982.247-26",
            "11.222.333/0001-81",
            "11222333000181",
            "11.222.333/0001-80",
            "12.ABC.345/01DE-35",
        ] {
            let text = format!("Dono: {document}, casado");
            assert_eq!(found(&text), [Finding::Document], "{document}");
        }
    }

    #[test]
    fn the_address_of_the_property_is_found_without_accents_or_kind() {
        let street = |text: &str| found(text) == [Finding::Street];
        assert!(street("Na R. das palmeiras  INVENTADAS, perto de tudo."));
        assert!(street("Fica nas quadras das Palmeiras Inventadas."));
        assert_eq!(found("Casa 1482"), [Finding::StreetNumber]);
        assert_eq!(found("Casa de 1482 m²"), []);
        assert_eq!(found("CEP 74000-123"), [Finding::ZipCode]);
        assert_eq!(found("CEP 74.000-999"), []);
    }

    #[test]
    fn a_short_street_or_number_is_found_only_with_what_names_it() {
        let own = OwnAddress {
            street: Some("Avenida T-63"),
            street_number: Some("12"),
            zip_code: None,
        };
        let found = |text| kinds(text, own);
        assert_eq!(found("Na Av. T-63"), [Finding::Street]);
        assert_eq!(found("São 12 lojas e 63 vagas"), []);
        assert_eq!(found("Fica no nº 12"), [Finding::StreetNumber]);
        let without = OwnAddress {
            street_number: Some("S/N"),
            ..OwnAddress::default()
        };
        assert_eq!(kinds("Rua s/n, casa 12", without), []);
    }

    #[test]
    fn an_email_and_a_price_are_found() {
        assert_eq!(found("Escreva para ana@exemplo.com.br."), [Finding::Email]);
        assert_eq!(found("Siga @imoveis_inventados"), []);
        assert_eq!(found("Por R$ 850000000 à vista"), [Finding::Price]);
        assert_eq!(found("Por r$1.350.000,00"), [Finding::Price]);
        assert_eq!(
            found("ana@exemplo.com ou (62) 99999-0000, R$ 10"),
            [Finding::Phone, Finding::Email, Finding::Price]
        );
    }

    #[test]
    fn each_piece_comes_as_it_was_written_and_none_is_left_out() {
        let text = "Ligue (62) 99999-0000 ou +55 62 3222-0000, fale com ana@exemplo.com. CPF 529.982.247-25 \
                    na Rua das PALMEIRAS Inventadas, nº 1482, CEP 74000-123, por R$ 1.350.000,00. Ou só 3222-0000";
        assert_eq!(
            findings(text, OWN),
            [
                (Finding::Phone, "(62) 99999-0000"),
                (Finding::Phone, "+55 62 3222-0000"),
                (Finding::Phone, "3222-0000"),
                (Finding::Email, "ana@exemplo.com"),
                (Finding::Document, "529.982.247-25"),
                (Finding::ZipCode, "74000-123"),
                (Finding::Street, "das PALMEIRAS Inventadas"),
                (Finding::StreetNumber, "1482"),
                (Finding::Price, "R$ 1.350.000,00"),
            ]
        );
    }

    #[test]
    fn a_description_only_of_numbers_is_read_as_fast_as_any_other() {
        let text = "1 ".repeat(2_500);
        let read: usize = numbers(&text).iter().map(|one| one.windows().count()).sum();
        assert!(read <= 2_500 * LONGEST, "{read}");
        // At the end of it, what is looked for is still found.
        let text = format!("{}ligue 62 99999-0000", "1 ".repeat(2_490));
        assert!(found(&text).contains(&Finding::Phone));
        let cnpj = format!("{} 11.222.333/0001-81", "7 ".repeat(20));
        assert!(found(&cnpj).contains(&Finding::Document));
    }
}
