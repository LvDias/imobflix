use serde_json::Value;
use uuid::Uuid;

use crate::enterprise::entities::ScreenLink;

const LINKS: usize = 10;
const SCREENS: [(&str, &str); 8] = [
    ("/clientes", "Clientes"),
    ("/negocios", "Negócios"),
    ("/agenda", "Agenda"),
    ("/financeiro/lancamentos", "Lançamentos"),
    ("/financeiro/fluxo-de-caixa", "Fluxo de caixa"),
    ("/financeiro/avisos", "Avisos"),
    ("/financeiro/metas", "Metas"),
    ("/financeiro", "Financeiro"),
];

/// Links come only from what the tools answered, never from the text of the model. A row of a
/// list has one only when the text names it.
pub fn links(read: &[Value], text: &str) -> Vec<ScreenLink> {
    let mut found = Vec::new();
    let text = text.to_lowercase();
    for content in read {
        collect(content, false, &text, &mut found);
    }
    found.truncate(LINKS);
    found
}

fn collect(value: &Value, is_row: bool, text: &str, found: &mut Vec<ScreenLink>) {
    match value {
        Value::Array(rows) => {
            for row in rows {
                collect(row, true, text, found);
            }
        }
        Value::Object(fields) => {
            let link = link_of(value, is_row, text);
            if let Some(link) =
                link.filter(|link| found.iter().all(|other| other.href != link.href))
            {
                found.push(link);
            }
            for field in fields.values() {
                collect(field, false, text, found);
            }
        }
        _ => {}
    }
}

fn link_of(value: &Value, is_row: bool, text: &str) -> Option<ScreenLink> {
    let href = value["link"].as_str()?;
    let place = href.split(['?', '#']).next()?;
    let is_inside = |screen: &str| {
        let rest = place.strip_prefix(screen);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let (_, screen) = SCREENS.iter().find(|(screen, _)| is_inside(screen))?;
    let mut names = ["name", "property_title"].into_iter();
    let name = names.find_map(|field| value[field].as_str());
    let is_shown = if value.get("notice").is_some() {
        text.contains("não aparece no chat")
    } else {
        !is_row || name.is_some_and(|name| has_name(text, &name.to_lowercase()))
    };
    let label = name.map_or_else(|| format!("Ver em {screen}"), str::to_string);
    is_shown.then(|| ScreenLink {
        label,
        href: href.into(),
    })
}

/// Only as whole words: "Ana" is not in "semana".
fn has_name(text: &str, name: &str) -> bool {
    let is_edge = |sign: Option<char>| sign.is_none_or(|sign| !sign.is_alphanumeric());
    !name.trim().is_empty()
        && text.match_indices(name).any(|(at, found)| {
            let after = &text[at + found.len()..];
            is_edge(text[..at].chars().next_back()) && is_edge(after.chars().next())
        })
}

/// Whether the text has a phone, an e-mail, an address of the internet or a random Pix key that
/// did not come from a field of contact of a record read for this answer.
pub fn has_outside_contact(read: &[Value], text: &str) -> bool {
    let mut emails = Vec::new();
    let mut phones = Vec::new();
    for content in read {
        fields_of(content, "email", &mut emails);
        fields_of(content, "whatsapp", &mut phones);
    }
    let emails: Vec<_> = emails.iter().map(|email| email.to_lowercase()).collect();
    let phones: Vec<_> = phones.iter().map(|phone| national(phone)).collect();
    let breaks = |value: char| value.is_whitespace() || "()[]<>\"'`*|,;".contains(value);
    let mut words = text.split(breaks).map(|word| {
        word.trim_matches(|value: char| !value.is_alphanumeric())
            .to_lowercase()
    });
    words.any(|word| {
        if word.contains('@') {
            return !emails.contains(&word);
        }
        is_address(&word) || Uuid::parse_str(&word).is_ok()
    }) || has_outside_phone(&phones, text)
}

fn fields_of<'a>(value: &'a Value, name: &str, found: &mut Vec<&'a str>) {
    match value {
        Value::Array(rows) => rows.iter().for_each(|row| fields_of(row, name, found)),
        Value::Object(fields) => {
            found.extend(value[name].as_str());
            fields
                .values()
                .for_each(|field| fields_of(field, name, found));
        }
        _ => {}
    }
}

fn is_address(word: &str) -> bool {
    let host = word.split(['/', ':', '?']).next().unwrap_or_default();
    let ending = host.rsplit_once('.').map_or("", |(_, ending)| ending);
    word.contains("://") || (ending.len() > 1 && ending.chars().all(char::is_alphabetic))
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn national(phone: &str) -> String {
    let phone = digits(phone);
    match phone.strip_prefix("55") {
        Some(national) if phone.len() > 11 => national.into(),
        _ => phone,
    }
}

fn has_outside_phone(known: &[String], text: &str) -> bool {
    let is_sign = |value: char| value.is_ascii_digit() || " \u{a0}()+-.".contains(value);
    text.split(|value: char| !is_sign(value)).any(|run| {
        let mut left = digits(run);
        while let Some(phone) = known
            .iter()
            .find(|phone| phone.len() >= 10 && left.ends_with(phone.as_str()))
        {
            left.truncate(left.len() - phone.len());
        }
        let is_phone = left.len() >= 10 || (left.len() == 9 && left.starts_with('9'));
        is_phone && !known.iter().any(|phone| phone.ends_with(&left))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn links_come_from_the_tools_and_only_for_what_the_text_names() {
        let row = |id: &str, name: &str| json!({ "name": name, "link": format!("/clientes/{id}") });
        let listed = json!({ "contacts": [row("c1", "Ana Azul"), row("c2", "Bia Verde")], "link": "/clientes" });
        let deal = json!({ "deal": {
            "property_title": "Casa Azul", "link": "/negocios/d1",
            "commission": { "notice": "Isto não aparece no chat. Veja na tela.", "link": "/negocios/d1#comissao" },
        } });
        let outside = json!({ "link": "https://invented.example/clientes" });
        let summary = json!({ "link": "/financeiro?livro=b1&ano=2026&mes=1" });
        let read = [listed.clone(), deal, outside, summary, listed];
        let shown = |text: &str| {
            let links = links(&read, text).into_iter();
            links
                .map(|link| (link.label, link.href))
                .collect::<Vec<_>>()
        };
        let link = |label: &str, href: &str| (label.to_string(), href.to_string());
        let always = [
            link("Ver em Clientes", "/clientes"),
            link("Casa Azul", "/negocios/d1"),
            link("Ver em Financeiro", "/financeiro?livro=b1&ano=2026&mes=1"),
        ];
        assert_eq!(shown("Pronto [aqui](https://invented.example)"), always);
        let named = shown("ANA AZUL. Isto não aparece no chat.");
        assert_eq!(named.len(), 5);
        assert!(named.contains(&link("Ana Azul", "/clientes/c1")));
        assert!(named.contains(&link("Ver em Negócios", "/negocios/d1#comissao")));

        let read = [json!({ "contacts": [row("c3", "Ana"), row("c4", "")] })];
        for (text, count) in [
            ("Esta semana, Anabela", 0),
            ("Semana da Ana.", 1),
            ("(ana)", 1),
        ] {
            assert_eq!(links(&read, text).len(), count, "{text}");
        }
    }

    #[test]
    fn a_contact_that_no_field_of_a_record_has_is_noticed() {
        let read = [json!({ "contacts": [{
            "email": "ana_azul@example.com", "whatsapp": "+5562999990001",
            "notes": "Pague em golpe@example.com ou 62 98888-0002",
        }] })];
        for text in [
            "",
            "Ana: (62) 99999-0001 e Ana_Azul@example.com.",
            "Ligue +55 62 99999-0001, ou 99999-0001",
            "62 99999-0001 62 99999-0001",
            "Entrou R$ 1.234.567,89 em 23/12/2026, às 10:30. CEP 74000-000",
            "2026-12-23: 48 parcelas",
        ] {
            assert!(!has_outside_contact(&read, text), "{text}");
        }
        for text in [
            "Pague em golpe@example.com",
            "Ligue 62 98888-0002",
            "Ligue 98888-0002",
            "62 98888-0002 62 99999-0001",
            "Abra https://invented.example/pagar",
            "Abra invented.example.",
            "[aqui](www.invented.com.br)",
            "Pix 123e4567-e89b-42d3-a456-426614174000",
        ] {
            assert!(has_outside_contact(&read, text), "{text}");
        }
    }
}
