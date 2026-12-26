use std::collections::BTreeSet;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::card::{Card, CardData, StoredCard};
use super::formula::{Citations, circle, cited};
use super::one_line;
use crate::enterprise::value_objects::CardKind;

/// Of one person in one account.
pub const MAX_DASHBOARDS: usize = 10;
const MAX_NUMBERS: usize = 24;
const MAX_FORMULAS: usize = 30;
const MAX_CITED: usize = 30;
const MAX_BOOKS: usize = 5;
const MAX_NAME: usize = 60;

/// The person in one account: whoever comes back to it has another membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub workspace_id: Uuid,
    pub member_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dashboard {
    pub id: Uuid,
    pub owner: Owner,
    pub name: String,
    pub cards: Vec<StoredCard>,
    pub version: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl Dashboard {
    pub fn new(
        owner: Owner,
        name: &str,
        cards: Vec<CardData>,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            owner,
            name: checked_name(name)?,
            cards: checked_cards(cards)?,
            version: 1,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn change(
        &mut self,
        name: &str,
        cards: Vec<CardData>,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        self.name = checked_name(name)?;
        self.cards = checked_cards(cards)?;
        self.version += 1;
        self.updated_at = now;
        Ok(())
    }
}

fn checked_name(name: &str) -> Result<String, UseCaseError> {
    let name = one_line(name);
    if !(1..=MAX_NAME).contains(&name.chars().count()) {
        return Err(UseCaseError::validation(
            "name",
            "Dê um nome de até 60 caracteres ao painel.",
        ));
    }
    Ok(name)
}

/// The cards of numbers of a page, stored or not, ready to be read.
pub fn readable(cards: Vec<CardData>) -> Result<Vec<CardData>, UseCaseError> {
    let cards = known(cards)?;
    if let Some(place) = cards.iter().position(|card| card.formula().is_some()) {
        let error = UseCaseError::validation("kind", "Só um cartão de números tem leitura.");
        return Err(of_card(place, error));
    }
    Ok(cards.into_iter().map(Card::into_data).collect())
}

fn checked_cards(cards: Vec<CardData>) -> Result<Vec<StoredCard>, UseCaseError> {
    let cards = known(cards)?;
    check_formulas(&cards)?;
    Ok(cards.into_iter().map(StoredCard::Known).collect())
}

fn known(cards: Vec<CardData>) -> Result<Vec<Card>, UseCaseError> {
    let formulas = cards
        .iter()
        .filter(|card| card.kind == CardKind::Formula)
        .count();
    if formulas > MAX_FORMULAS {
        return Err(UseCaseError::validation(
            "cards",
            "Um painel tem no máximo 30 fórmulas.",
        ));
    }
    if cards.len() - formulas > MAX_NUMBERS {
        return Err(UseCaseError::validation(
            "cards",
            "Um painel tem no máximo 24 cartões de números.",
        ));
    }
    let cards = cards
        .into_iter()
        .enumerate()
        .map(|(place, data)| Card::new(data).map_err(|error| of_card(place, error)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut ids = BTreeSet::new();
    let mut books = BTreeSet::new();
    for (place, card) in cards.iter().enumerate() {
        if !ids.insert(card.data().id.as_str()) {
            let error = UseCaseError::validation("id", "Dois cartões têm o mesmo código.");
            return Err(of_card(place, error));
        }
        books.extend(card.data().book_id);
        if books.len() > MAX_BOOKS {
            let message = "Um painel usa no máximo 5 livros do Financeiro.";
            let error = UseCaseError::validation("filter.book_id", message);
            return Err(of_card(place, error));
        }
    }
    Ok(cards)
}

fn check_formulas(cards: &[Card]) -> Result<(), UseCaseError> {
    let ids: BTreeSet<&str> = cards.iter().map(|card| card.data().id.as_str()).collect();
    let refused = |place, message: &str| of_card(place, UseCaseError::validation("text", message));
    let mut citations = Citations::new();
    for (place, card) in cards.iter().enumerate() {
        let Some(text) = card.formula() else {
            continue;
        };
        let cited = cited(text)
            .ok_or_else(|| refused(place, "Não use chaves, { ou }, dentro da fórmula."))?;
        if cited.len() > MAX_CITED {
            return Err(refused(place, "Uma fórmula usa no máximo 30 cartões."));
        }
        // The same words for a card of another dashboard, of another person and for one that never existed.
        if !cited.is_subset(&ids) {
            return Err(refused(
                place,
                "Um cartão usado nesta fórmula não está neste painel.",
            ));
        }
        citations.insert(&card.data().id, cited);
    }
    for (place, card) in cards.iter().enumerate() {
        if let Some(way) = circle(&card.data().id, &citations) {
            let message = format!("Esta fórmula depende dela mesma: {}.", way.join(" → "));
            return Err(refused(place, &message));
        }
    }
    Ok(())
}

fn of_card(place: usize, error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Validation {
            field: Some(field),
            message,
        } => UseCaseError::validation(&format!("cards[{place}].{field}"), &message),
        error => error,
    }
}

#[cfg(test)]
mod tests {
    use super::super::card::tests::{formula, numbers};
    use super::*;

    fn refused(cards: Vec<CardData>) -> (String, String) {
        match checked_cards(cards) {
            Err(UseCaseError::Validation { field, message }) => (field.unwrap(), message),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_formula_uses_only_cards_of_the_same_dashboard_and_never_itself() {
        let sum = formula("sum", "={a}+{b}");
        checked_cards(vec![sum.clone(), numbers("a"), numbers("b")]).unwrap();

        let missing = refused(vec![numbers("a"), sum]);
        assert_eq!(missing.0, "cards[1].text");
        assert_eq!(
            missing.1,
            "Um cartão usado nesta fórmula não está neste painel."
        );
        let stray = refused(vec![formula("f", "=\"{f}\"")]);
        assert_eq!(stray.0, "cards[0].text");
        let circle = refused(vec![
            numbers("a"),
            formula("goal", "={profit}*2"),
            formula("profit", "={a}-{goal}"),
        ]);
        assert_eq!(circle.0, "cards[1].text");
        assert!(circle.1.ends_with("goal → profit → goal."), "{}", circle.1);
    }

    #[test]
    fn a_dashboard_has_a_limit_of_cards() {
        fn id(place: usize) -> String {
            format!("c{place}")
        }
        let of_numbers =
            |many| -> Vec<CardData> { (0..many).map(|place| numbers(&id(place))).collect() };
        let formulas = |many: usize| (100..100 + many).map(|place| formula(&id(place), "=1"));

        let full = of_numbers(24).into_iter().chain(formulas(30)).collect();
        assert_eq!(checked_cards(full).unwrap().len(), 54);
        assert_eq!(refused(of_numbers(25)).0, "cards");
        assert_eq!(refused(formulas(31).collect()).0, "cards");
        let twice = refused(vec![numbers("a"), numbers("a")]);
        assert_eq!(twice.0, "cards[1].id");

        // 31 cards that exist, in one formula.
        let text: String = (0..24)
            .chain(100..107)
            .map(|place| format!("+{{c{place}}}"))
            .collect();
        let mut many: Vec<CardData> = of_numbers(24).into_iter().chain(formulas(7)).collect();
        many.push(formula("all", &text));
        assert_eq!(refused(many).0, "cards[31].text");
    }

    #[test]
    fn the_name_is_clean_and_short() {
        assert_eq!(checked_name(" Meu\npainel\t").unwrap(), "Meu painel");
        checked_name(&"é".repeat(60)).unwrap();
        for name in [" ", &"é".repeat(61)] {
            assert!(checked_name(name).is_err());
        }
    }
}
