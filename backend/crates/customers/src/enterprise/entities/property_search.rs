use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::{SearchPurpose, SearchedCategory, text};

pub const MAX_SEARCHED_DISTRICTS: usize = 10;
const MOST_BEDROOMS: i16 = 5;

/// What a customer looks for. Every field is optional, and none is a free text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PropertySearch {
    pub purpose: Option<SearchPurpose>,
    pub state: Option<String>,
    pub city: Option<String>,
    pub districts: Vec<String>,
    pub categories: Vec<SearchedCategory>,
    pub bedrooms_from: Option<i16>,
    pub price_from_cents: Option<i64>,
    pub price_to_cents: Option<i64>,
}

fn price(field: &str, value: Option<i64>) -> Result<Option<i64>, UseCaseError> {
    if value == Some(0) {
        return Err(UseCaseError::validation(
            field,
            "Informe um valor maior que zero.",
        ));
    }
    text::cents(field, value)
}

fn without_repeated<T: PartialEq>(items: Vec<T>) -> Vec<T> {
    let mut kept = Vec::new();
    for item in items {
        if !kept.contains(&item) {
            kept.push(item);
        }
    }
    kept
}

impl PropertySearch {
    /// What a person typed: without the empty and the repeated, and refused when a field makes no sense alone.
    pub fn checked(self) -> Result<Self, UseCaseError> {
        let refused = |field, message| Err(UseCaseError::validation(field, message));
        let mut districts = Vec::new();
        for district in self.districts {
            districts.extend(text::line("districts", Some(district), text::SHORT)?);
        }
        let search = Self {
            purpose: self.purpose,
            state: text::state(self.state)?,
            city: text::line("city", self.city, text::SHORT)?,
            districts: without_repeated(districts),
            categories: without_repeated(self.categories),
            bedrooms_from: self.bedrooms_from,
            price_from_cents: price("price_from_cents", self.price_from_cents)?,
            price_to_cents: price("price_to_cents", self.price_to_cents)?,
        };
        if search.city.is_some() && search.state.is_none() {
            return refused("state", "Escolha o estado da cidade.");
        }
        if search.city.is_none() && !search.districts.is_empty() {
            return refused("city", "Escolha a cidade dos bairros.");
        }
        if search.city.is_none() && search.state.is_some() {
            return refused("city", "Escolha a cidade.");
        }
        if search.districts.len() > MAX_SEARCHED_DISTRICTS {
            return refused("districts", "Escolha até 10 bairros.");
        }
        let bedrooms = 1..=MOST_BEDROOMS;
        if search
            .bedrooms_from
            .is_some_and(|least| !bedrooms.contains(&least))
        {
            return refused("bedrooms_from", "Escolha de 1 a 5 quartos.");
        }
        let has_price = search.price_from_cents.or(search.price_to_cents).is_some();
        if has_price && search.purpose.is_none() {
            return refused("purpose", "Escolha comprar ou alugar para usar o preço.");
        }
        if let (Some(from), Some(to)) = (search.price_from_cents, search.price_to_cents)
            && to < from
        {
            return refused(
                "price_to_cents",
                "O preço final deve ser igual ou maior que o inicial.",
            );
        }
        Ok(search)
    }

    /// Comprar or alugar alone would bring every property of the account, and nothing filled brings nothing.
    pub fn is_filled(&self) -> bool {
        *self
            != Self {
                purpose: self.purpose,
                ..Self::default()
            }
    }

    /// The names of the fields that are not the same in `other`.
    pub fn changed_fields(&self, other: &Self) -> Vec<&'static str> {
        [
            ("purpose", self.purpose != other.purpose),
            ("state", self.state != other.state),
            ("city", self.city != other.city),
            ("districts", self.districts != other.districts),
            ("categories", self.categories != other.categories),
            ("bedrooms_from", self.bedrooms_from != other.bedrooms_from),
            (
                "price_from_cents",
                self.price_from_cents != other.price_from_cents,
            ),
            (
                "price_to_cents",
                self.price_to_cents != other.price_to_cents,
            ),
        ]
        .into_iter()
        .filter_map(|(field, has_changed)| has_changed.then_some(field))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> PropertySearch {
        PropertySearch {
            purpose: Some(SearchPurpose::Sale),
            state: Some("go".into()),
            city: Some("  Goiânia ".into()),
            districts: vec![
                "Bueno".into(),
                " ".into(),
                " Bueno".into(),
                "Marista".into(),
            ],
            categories: vec![SearchedCategory::House, SearchedCategory::House],
            bedrooms_from: Some(3),
            price_from_cents: Some(100),
            price_to_cents: Some(100),
        }
    }

    #[test]
    fn what_was_typed_is_kept_without_the_empty_and_the_repeated() {
        let search = whole().checked().unwrap();
        assert_eq!(
            search,
            PropertySearch {
                state: Some("GO".into()),
                city: Some("Goiânia".into()),
                districts: vec!["Bueno".into(), "Marista".into()],
                categories: vec![SearchedCategory::House],
                ..whole()
            }
        );
        assert_eq!(
            PropertySearch::default().checked().unwrap(),
            PropertySearch::default()
        );
    }

    #[test]
    fn what_makes_no_sense_alone_is_refused_on_its_field() {
        let refused = [
            (
                PropertySearch {
                    purpose: None,
                    ..whole()
                },
                "purpose",
            ),
            (
                PropertySearch {
                    state: None,
                    ..whole()
                },
                "state",
            ),
            (
                PropertySearch {
                    city: None,
                    ..whole()
                },
                "city",
            ),
            (
                PropertySearch {
                    city: None,
                    districts: vec![],
                    ..whole()
                },
                "city",
            ),
            (
                PropertySearch {
                    districts: (0..11).map(|n| format!("Setor {n}")).collect(),
                    ..whole()
                },
                "districts",
            ),
            (
                PropertySearch {
                    bedrooms_from: Some(0),
                    ..whole()
                },
                "bedrooms_from",
            ),
            (
                PropertySearch {
                    bedrooms_from: Some(6),
                    ..whole()
                },
                "bedrooms_from",
            ),
            (
                PropertySearch {
                    price_from_cents: Some(0),
                    ..whole()
                },
                "price_from_cents",
            ),
            (
                PropertySearch {
                    price_to_cents: Some(99),
                    ..whole()
                },
                "price_to_cents",
            ),
        ];
        for (search, expected) in refused {
            let UseCaseError::Validation { field, .. } = search.checked().unwrap_err() else {
                panic!("not of a field");
            };
            assert_eq!(field.as_deref(), Some(expected));
        }
    }

    #[test]
    fn nothing_filled_or_only_the_purpose_is_not_a_search() {
        let only_purpose = PropertySearch {
            purpose: Some(SearchPurpose::Rent),
            ..Default::default()
        };
        assert!(!PropertySearch::default().is_filled());
        assert!(!only_purpose.is_filled());
        assert!(
            PropertySearch {
                bedrooms_from: Some(1),
                ..Default::default()
            }
            .is_filled()
        );
        assert_eq!(
            PropertySearch::default().changed_fields(&only_purpose),
            ["purpose"]
        );
        assert_eq!(whole().changed_fields(&PropertySearch::default()).len(), 8);
    }
}
