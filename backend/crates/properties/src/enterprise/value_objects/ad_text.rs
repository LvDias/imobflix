use super::options::AdChannel;
use super::site_text::{Finding, OwnAddress, Piece, described, findings, is_in, prices, words};

impl AdChannel {
    /// In characters. Where each one comes from is in `docs/product/ad-texts.md`.
    pub fn limit(self) -> usize {
        match self {
            Self::Portal => 3000,
            Self::Instagram => 2200,
            Self::Whatsapp => 4096,
        }
    }
}

const PORTAL_MINIMUM: usize = 50;
const HASHTAGS: usize = 30;
const MENTIONS: usize = 20;

/// Of the property, to compare with what the text says.
pub struct AdFacts<'a> {
    pub own: OwnAddress<'a>,
    pub amounts_cents: Vec<i64>,
}

const DELIVERY: [&str; 5] = ["entrega", "entregas", "chaves", "conclusao", "previsao"];
const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "marco",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];
/// How many words after "entrega" the date may be.
const NEAR: usize = 6;

const GAINS: [&[&str]; 14] = [
    &["lucro"],
    &["lucros"],
    &["lucrativo"],
    &["lucrativa"],
    &["rentabilidade"],
    &["rentavel"],
    &["valorizacao"],
    &["vai", "valorizar"],
    &["renda", "garantida"],
    &["retorno", "garantido"],
    &["aluguel", "garantido"],
    &["investimento", "garantido"],
    &["investimento", "seguro"],
    &["sem", "risco"],
];

const LIMITERS: [&str; 9] = [
    "so",
    "somente",
    "apenas",
    "exclusivo",
    "exclusivamente",
    "preferencia",
    "sem",
    "nao",
    "proibido",
];
/// May be between "somente" and who it is about.
const BETWEEN: [&str; 13] = [
    "para",
    "a",
    "o",
    "as",
    "os",
    "de",
    "por",
    "com",
    "ter",
    "aceita",
    "aceitam",
    "aceitamos",
    "alugamos",
];
const PEOPLE: [&str; 27] = [
    "casal",
    "casais",
    "solteiro",
    "solteiros",
    "homem",
    "homens",
    "mulher",
    "mulheres",
    "crianca",
    "criancas",
    "filho",
    "filhos",
    "gestante",
    "gestantes",
    "idoso",
    "idosos",
    "jovens",
    "brasileiros",
    "estrangeiro",
    "estrangeiros",
    "deficiente",
    "deficientes",
    "cadeirantes",
    "gays",
    "evangelicos",
    "catolicos",
    "cristaos",
];

/// Said to the person and never a reason to refuse: the search may be wrong, and it is they who publish.
pub fn warnings(channel: AdChannel, text: &str, facts: &AdFacts<'_>) -> Vec<String> {
    let words = words(text);
    let mut found = Vec::new();
    let private = findings(text, facts.own);
    let private = private.into_iter().filter(|(it, _)| *it != Finding::Price);
    if let Some(private) = described(private) {
        found.push(format!(
            "Parece ter {private}. Confira se pode sair no anúncio."
        ));
    }
    let mut say = |before: &str, pieces: Vec<&str>, after: &str| {
        if !pieces.is_empty() {
            found.push(format!("{before} {}. {after}", quoted(&pieces)));
        }
    };
    say(
        "Cita um valor que não está na ficha do imóvel:",
        other_amounts(text, &facts.amounts_cents),
        "Confira se o preço mudou.",
    );
    say(
        "Cita uma data de entrega:",
        deliveries(text, &words),
        "O que o anúncio promete pode ser cobrado de você.",
    );
    say(
        "Pode prometer ganho:",
        phrases(text, &words, &GAINS),
        "Só escreva o que você consegue provar.",
    );
    let mut leaves_out = left_out(text, &words);
    leaves_out.extend(phrases(text, &words, &[&["boa", "aparencia"]]));
    say(
        "Pode deixar pessoas de fora:",
        leaves_out,
        "Descreva o imóvel, e não quem pode morar nele.",
    );
    if !has_creci(&words) {
        found.push("Falta o número do seu CRECI. Ele é obrigatório em todo anúncio.".into());
    }
    found.extend(of_channel(channel, text));
    found
}

fn quoted(pieces: &[&str]) -> String {
    let mut seen: Vec<String> = Vec::new();
    for piece in pieces {
        let piece = format!("“{piece}”");
        if !seen.contains(&piece) {
            seen.push(piece);
        }
    }
    seen.join(", ")
}

fn piece<'a>(text: &'a str, words: &[Piece]) -> &'a str {
    match words {
        [first, .., last] => &text[first.at.start..last.at.end],
        [only] => &text[only.at.clone()],
        [] => "",
    }
}

fn phrases<'a>(text: &'a str, words: &[Piece], wanted: &[&[&str]]) -> Vec<&'a str> {
    let found = wanted.iter().flat_map(|phrase| {
        let there = words.windows(phrase.len());
        there.filter(move |there| {
            there
                .iter()
                .map(|word| word.text.as_str())
                .eq(phrase.iter().copied())
        })
    });
    found.map(|there| piece(text, there)).collect()
}

/// The words from the one `at` to the end of its sentence.
fn sentence<'a>(text: &str, words: &'a [Piece], at: usize) -> &'a [Piece] {
    let words = &words[at..];
    let ends = words.windows(2).position(|two| match two {
        [one, next] => {
            let gap = &text[one.at.end..next.at.start];
            gap.contains('\n') || (gap.contains(['.', '!', '?', ';']) && gap.ends_with(' '))
        }
        _ => false,
    });
    ends.map_or(words, |last| &words[..=last])
}

/// "somente casais", "não aceitamos crianças".
fn left_out<'a>(text: &'a str, words: &[Piece]) -> Vec<&'a str> {
    let limiters = words.iter().enumerate();
    let limiters = limiters.filter(|(_, word)| is_in(&LIMITERS, Some(word)));
    let found = limiters.filter_map(|(at, _)| {
        let near = sentence(text, words, at);
        let who = near
            .iter()
            .skip(1)
            .position(|word| !is_in(&BETWEEN, Some(word)))?
            + 1;
        is_in(&PEOPLE, near.get(who)).then(|| piece(text, &near[..=who]))
    });
    found.collect()
}

fn deliveries<'a>(text: &'a str, words: &[Piece]) -> Vec<&'a str> {
    let is_date = |word: &Piece| {
        let is_year = word.text.len() == 4
            && word.text.starts_with("20")
            && word.text.bytes().all(|byte| byte.is_ascii_digit());
        is_year || is_in(&MONTHS, Some(word))
    };
    let starts = words.iter().enumerate();
    let starts = starts.filter(|(_, word)| is_in(&DELIVERY, Some(word)));
    let found = starts.filter_map(|(at, _)| {
        let near = sentence(text, words, at);
        let near = &near[..near.len().min(1 + NEAR)];
        let last = near.iter().rposition(is_date)?;
        Some(piece(text, &near[..=last]))
    });
    found.collect()
}

/// "CRECI-GO nº 12.345".
fn has_creci(words: &[Piece]) -> bool {
    let has_number = |word: &Piece| word.text.contains(|c: char| c.is_ascii_digit());
    let mut places = words.iter().enumerate();
    places.any(|(at, word)| {
        word.text.starts_with("creci") && words[at..].iter().take(5).any(has_number)
    })
}

/// "R$ 450 mil" and "R$ 1,2 milhão" too, with the word in the piece.
fn other_amounts<'a>(text: &'a str, own_cents: &[i64]) -> Vec<&'a str> {
    let amounts = prices(text).into_iter().filter_map(|span| {
        let written = text[span.clone()].trim_start_matches(|c: char| !c.is_ascii_digit());
        let after = &text[span.end..];
        let word = words(after).into_iter().next();
        let word = word.filter(|word| after[..word.at.start].trim().is_empty());
        let times = word.as_ref().and_then(|word| match word.text.as_str() {
            "mil" => Some(1_000),
            "mi" | "milhao" | "milhoes" => Some(1_000_000),
            _ => None,
        });
        let end = match (&word, times) {
            (Some(word), Some(_)) => span.end + word.at.end,
            _ => span.end,
        };
        let is_own = cents(written, times.unwrap_or(1)).is_some_and(|it| own_cents.contains(&it));
        (!is_own).then(|| &text[span.start..end])
    });
    amounts.collect()
}

/// "1.350.000,00", "1,2" of a million, and "1.2" too: a point is of the thousands only before three digits.
/// `None` when it is too large to be of a property.
fn cents(written: &str, times: i64) -> Option<i64> {
    let is_decimal = |(_, after): &(&str, &str)| after.len() != 3;
    let (whole, fraction) = match written.rsplit_once(',') {
        Some(parts) => parts,
        None => written
            .rsplit_once('.')
            .filter(is_decimal)
            .unwrap_or((written, "")),
    };
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    let digits = fraction.len().min(6);
    let part: i64 = format!("{:0<6}", &fraction[..digits]).parse().ok()?;
    let millionths = whole.parse::<i64>().ok()?.checked_mul(1_000_000)?;
    let millionths = millionths.checked_add(part)?;
    i64::try_from(i128::from(millionths) * i128::from(times) / 10_000).ok()
}

fn of_channel(channel: AdChannel, text: &str) -> Option<String> {
    let signs = |sign: char| text.matches(sign).count();
    match channel {
        AdChannel::Portal if text.chars().count() < PORTAL_MINIMUM => Some(format!(
            "Portais podem recusar um texto com menos de {PORTAL_MINIMUM} caracteres."
        )),
        AdChannel::Instagram if signs('#') > HASHTAGS => Some(format!(
            "O Instagram aceita até {HASHTAGS} hashtags por publicação."
        )),
        AdChannel::Instagram if signs('@') > MENTIONS => Some(format!(
            "O Instagram aceita até {MENTIONS} menções com @ por publicação."
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGNED: &str = "Ana Exemplo, CRECI-GO 12345.";

    fn of(channel: AdChannel, text: &str) -> Vec<String> {
        let facts = AdFacts {
            own: OwnAddress {
                street: Some("Rua das Palmeiras Inventadas"),
                condominium: Some("Residencial Inventado"),
                block: Some("B"),
                unit: Some("1203"),
                ..OwnAddress::default()
            },
            amounts_cents: vec![65_000_000, 48_000, 120_000_000],
        };
        warnings(channel, text, &facts)
    }

    /// Of a text that is signed, on WhatsApp, which adds none of its own.
    fn found(text: &str) -> Vec<String> {
        of(AdChannel::Whatsapp, &format!("{text} {SIGNED}"))
    }

    #[test]
    fn a_common_text_has_nothing_to_warn() {
        for text in [
            "Apartamento de 3 quartos, Setor Bueno. Venda: R$ 650.000,00. Condomínio: R$ 480,00 por mês.",
            "Por R$ 650 mil, ou R$ 1,2 milhão com a loja. R$ 1.200.000 e R$1.2 mi também.",
            "Não aceita permuta. Casa para casais e famílias com filhos, só 10 minutos do centro.",
            "Chaves na mão. Prédio entregue em 2019. Boa iluminação, sem garagem.",
        ] {
            assert_eq!(found(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn what_may_be_private_comes_with_its_piece() {
        assert_eq!(
            found(
                "Na Rua das PALMEIRAS Inventadas, Residencial Inventado, bloco B, apto 1203. Dono: 62 99999-0000."
            ),
            [
                "Parece ter telefone “62 99999-0000”; rua do imóvel “das PALMEIRAS Inventadas”; \
                 condomínio do imóvel “Inventado”; bloco do imóvel “bloco B”; unidade do imóvel “1203”. \
                 Confira se pode sair no anúncio."
            ]
        );
    }

    #[test]
    fn a_price_that_is_not_of_the_property_is_warned_as_it_was_written() {
        for (text, piece) in [
            ("Por R$ 700.000,00.", "“R$ 700.000,00”"),
            ("Por R$ 700 mil!", "“R$ 700 mil”"),
            ("Por R$ 1,3 milhão", "“R$ 1,3 milhão”"),
            ("De R$ 650.000 por R$ 650", "“R$ 650”"),
            ("R$ 99999999999999999999999", "“R$ 99999999999999999999999”"),
        ] {
            let warned = found(text);
            assert_eq!(warned.len(), 1, "{text} {warned:?}");
            assert!(
                warned[0].contains(&format!("{piece}. Confira")),
                "{warned:?}"
            );
        }
    }

    #[test]
    fn a_delivery_date_a_gain_and_who_is_left_out_are_warned() {
        for (text, piece) in [
            (
                "Entrega prevista para dezembro de 2027",
                "data de entrega: “Entrega prevista para dezembro de 2027”",
            ),
            (
                "CHAVES em 03/2028, com lazer",
                "data de entrega: “CHAVES em 03/2028”",
            ),
            ("Alta valorização na região", "ganho: “valorização”"),
            (
                "Renda garantida, sem risco",
                "ganho: “Renda garantida”, “sem risco”",
            ),
            ("Somente para casais", "de fora: “Somente para casais”"),
            (
                "Não aceitamos crianças",
                "de fora: “Não aceitamos crianças”",
            ),
            ("Moradores de boa aparência", "de fora: “boa aparência”"),
        ] {
            let warned = found(text);
            assert_eq!(warned.len(), 1, "{text} {warned:?}");
            assert!(warned[0].contains(piece), "{warned:?}");
        }
    }

    #[test]
    fn the_creci_is_there_only_with_its_number() {
        for text in [
            "CRECI-GO 12345",
            "Creci/GO nº 12.345-F",
            "creci 1",
            "CRECI-SP E-123",
        ] {
            assert_eq!(
                of(AdChannel::Whatsapp, text),
                Vec::<String>::new(),
                "{text}"
            );
        }
        for text in [
            "Casa boa",
            "CRECI",
            "CRECI ativo. Ligue e venha ver. 3 quartos",
        ] {
            let warned = of(AdChannel::Whatsapp, text);
            assert_eq!(warned.len(), 1, "{text}");
            assert!(warned[0].contains("CRECI"), "{warned:?}");
        }
    }

    #[test]
    fn each_channel_has_its_own_rules() {
        let short = |channel| of(channel, SIGNED).len();
        assert_eq!(short(AdChannel::Portal), 1);
        assert_eq!(short(AdChannel::Instagram), 0);
        let tags = |sign: &str, count| format!("{SIGNED} {}", sign.repeat(count));
        let warned = |text: &str| of(AdChannel::Instagram, text).len();
        assert_eq!(warned(&tags("#casa ", 30)), 0);
        assert_eq!(warned(&tags("#casa ", 31)), 1);
        assert_eq!(warned(&tags("@ana ", 21)), 1);
        assert_eq!(of(AdChannel::Whatsapp, &tags("#casa ", 31)).len(), 0);
    }
}
