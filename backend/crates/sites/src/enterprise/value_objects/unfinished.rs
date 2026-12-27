use shared_kernel::UseCaseError;

use super::text::hyphenated;

/// What a suggested text asks for: "[seu contato]", "[sua cidade]".
const OWNERS: [&str; 4] = ["seu", "sua", "seus", "suas"];
/// What somebody writes to fill in later: "[preencher]", "[inserir telefone]".
const ORDERS: [&str; 9] = [
    "preencha",
    "preencher",
    "insira",
    "inserir",
    "escreva",
    "escrever",
    "coloque",
    "colocar",
    "completar",
];
/// Alone in the brackets: "[nome]" and "[e-mail]", never "[cidade jardim]".
const FIELDS: [&str; 13] = [
    "nome",
    "contato",
    "telefone",
    "celular",
    "whatsapp",
    "e-mail",
    "email",
    "endereco",
    "cidade",
    "bairro",
    "creci",
    "imobiliaria",
    "empresa",
];
/// Longer than this, it is a sentence between brackets.
const MAX_LETTERS: usize = 60;

/// The first part of a suggested text that nobody filled in, with its brackets. Any other text between brackets is
/// of the broker: "[Novo]", "[85 m²]", "[aceita permuta]".
pub fn unfinished(text: &str) -> Option<&str> {
    text.match_indices('[').find_map(|(start, _)| {
        let inside = text[start + 1..].split(['[', ']']).next()?;
        let end = start + 1 + inside.len();
        let is_closed = text[end..].starts_with(']');
        (is_closed && asks_for_something(inside)).then(|| &text[start..=end])
    })
}

fn asks_for_something(inside: &str) -> bool {
    if inside.chars().count() > MAX_LETTERS {
        return false;
    }
    let words = hyphenated(inside);
    let first = words.split('-').next().unwrap_or_default();
    // "[x]" is an item of a list.
    let blank = inside.trim();
    let is_blank = blank.chars().count() > 1 && blank.chars().all(|c| "._…xX".contains(c));
    is_blank || OWNERS.contains(&first) || ORDERS.contains(&first) || FIELDS.contains(&&*words)
}

/// For a text that is saved to be read by the public.
pub fn require_finished(field: &str, text: Option<&str>) -> Result<(), UseCaseError> {
    match text.and_then(unfinished) {
        None => Ok(()),
        Some(part) => Err(UseCaseError::validation(
            field,
            &format!("Troque {part} pelo que falta."),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_waits_for_the_broker_is_unfinished() {
        for (text, part) in [
            (
                "Autorizo [seu nome ou imobiliária] e [seu contato].",
                "[seu nome ou imobiliária]",
            ),
            ("Fale com Ana ou [ SEU  contato ]", "[ SEU  contato ]"),
            ("[Novo] em [sua cidade]", "[sua cidade]"),
            ("Ligue: [Telefone]", "[Telefone]"),
            ("[E-mail]", "[E-mail]"),
            ("[imobiliária]", "[imobiliária]"),
            ("[preencher depois]", "[preencher depois]"),
            ("[...]", "[...]"),
            ("[XXX]", "[XXX]"),
            ("[[seu nome]]", "[seu nome]"),
        ] {
            assert_eq!(unfinished(text), Some(part), "{text}");
        }
        for text in [
            "Casas em Goiânia",
            "[Novo] Casa no centro",
            "[85 m²] [aceita permuta] [2 vagas]",
            "[Cidade Jardim] a 5 minutos",
            "[Seul] e [suíte]",
            "[x] Piscina [X] Churrasqueira [ ] Sauna [a] [.]",
            "[nome de rua com história]",
            "[]",
            "[ ]",
            "seu contato",
            "[seu contato",
            "seu contato]",
            "[seu contato, que eu guardo por cinco anos para poder provar a autorização que você deu]",
        ] {
            assert_eq!(unfinished(text), None, "{text}");
        }
    }
}
