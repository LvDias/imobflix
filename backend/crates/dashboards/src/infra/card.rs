//! One form of a card for the contract and for the database, so that what is stored is what the page sent.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::UseCaseError;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::enterprise::entities::{Card, CardData, MIN_SIZE, StoredCard};
use crate::enterprise::value_objects::{
    CardKind, Chart, Format, Grouping, Measure, Period, Source,
};

macro_rules! option_dtos {
    ($($dto:ident = $option:ident { $($variant:ident),+ $(,)? })+) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
            #[serde(rename_all = "snake_case")]
            pub enum $dto {
                $($variant),+
            }

            impl From<$option> for $dto {
                fn from(option: $option) -> Self {
                    match option {
                        $($option::$variant => Self::$variant),+
                    }
                }
            }

            impl From<$dto> for $option {
                fn from(dto: $dto) -> Self {
                    match dto {
                        $($dto::$variant => Self::$variant),+
                    }
                }
            }
        )+
    };
}

option_dtos! {
    DashboardChartDto = Chart { Number, Bar, Line, Area, Donut, Table }
    DashboardFormatDto = Format { Money, Number, Percent }
    DashboardSourceDto = Source {
        FinanceResults, OpenDeals, ClosedDeals, LostDeals, Customers, Properties, RentalMonth,
        CreditCard
    }
    DashboardMeasureDto = Measure {
        Income, Expense, Result, Balance, Count, Value, ToReceive, Late, ToTransfer, Fee,
        ToPay, Available
    }
    DashboardGroupingDto = Grouping {
        Month, Category, Stage, Reason, Origin, Status, Purpose, PropertyCategory
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardCardKindDto {
    Numbers,
    Formula,
    /// Only in an answer: a newer version stored it, and this one does not read it.
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardFilterDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_id: Option<Uuid>,
    /// A credit card of the book. Only in `credit_card`, which always has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_id: Option<Uuid>,
    /// Counts also what is not settled yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_pending: Option<bool>,
}

/// A card of numbers without what only the page draws.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardAskDto {
    /// Chosen by the page and given back with the answer.
    #[schema(max_length = 36, example = "income")]
    pub id: String,
    pub source: DashboardSourceDto,
    /// One, or two of money in groups, as income and expense by month.
    #[schema(min_items = 1, max_items = 2)]
    pub measures: Vec<DashboardMeasureDto>,
    pub group_by: Option<DashboardGroupingDto>,
    /// `this_month`, `last_month`, `this_year`, `last_12_months` or a month, as 2026-05.
    #[schema(example = "this_month")]
    pub period: Option<String>,
    pub filter: Option<DashboardFilterDto>,
}

impl From<DashboardAskDto> for DashboardCardDto {
    fn from(ask: DashboardAskDto) -> Self {
        Self {
            id: ask.id,
            kind: DashboardCardKindDto::Numbers,
            title: None,
            // Any that fits: the numbers depend on neither the size nor the chart.
            width: MIN_SIZE,
            height: MIN_SIZE,
            chart: Some(match ask.group_by {
                Some(_) => DashboardChartDto::Table,
                None => DashboardChartDto::Number,
            }),
            source: Some(ask.source),
            measures: ask.measures,
            group_by: ask.group_by,
            period: ask.period,
            filter: ask.filter,
            text: None,
            format: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardCardDto {
    /// Chosen by the page, with letters, digits, `-` and `_`, and unique in the dashboard. A formula cites it as `{id}`.
    #[schema(max_length = 36, example = "income")]
    pub id: String,
    pub kind: DashboardCardKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(max_length = 60)]
    pub title: Option<String>,
    /// In columns of a grid of 12. The cards fill it in the order of the list.
    #[schema(minimum = 3, maximum = 12)]
    pub width: u16,
    /// In steps of the grid.
    #[schema(minimum = 3, maximum = 12)]
    pub height: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<DashboardChartDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<DashboardSourceDto>,
    /// One, or two of money in groups, as income and expense by month.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<DashboardMeasureDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_by: Option<DashboardGroupingDto>,
    /// `this_month`, `last_month`, `this_year`, `last_12_months` or a month, as 2026-05.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "this_month")]
    pub period: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<DashboardFilterDto>,
    /// The formula. Up to 1,000 characters, with each cited card counted as one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<DashboardFormatDto>,
}

impl DashboardCardDto {
    pub fn into_data(self) -> Result<CardData, UseCaseError> {
        let kind = match self.kind {
            DashboardCardKindDto::Numbers => CardKind::Numbers,
            DashboardCardKindDto::Formula => CardKind::Formula,
            DashboardCardKindDto::Unknown => {
                return Err(UseCaseError::validation(
                    "kind",
                    "Esta versão não conhece este cartão. Tire-o para salvar o painel.",
                ));
            }
        };
        let parse = |period: String| {
            Period::parse(&period)
                .ok_or_else(|| UseCaseError::validation("period", "Escolha um período válido."))
        };
        let period = self.period.map(parse).transpose()?;
        let filter = self.filter.as_ref();
        Ok(CardData {
            kind,
            period,
            book_id: filter.and_then(|filter| filter.book_id),
            category_id: filter.and_then(|filter| filter.category_id),
            stage_id: filter.and_then(|filter| filter.stage_id),
            card_id: filter.and_then(|filter| filter.card_id),
            with_pending: filter.and_then(|filter| filter.with_pending) == Some(true),
            id: self.id,
            title: self.title,
            width: self.width,
            height: self.height,
            chart: self.chart.map(Into::into),
            source: self.source.map(Into::into),
            measures: self.measures.into_iter().map(Into::into).collect(),
            group_by: self.group_by.map(Into::into),
            text: self.text,
            format: self.format.map(Into::into),
        })
    }
}

impl From<&StoredCard> for DashboardCardDto {
    fn from(card: &StoredCard) -> Self {
        let card = match card {
            StoredCard::Known(card) => card.data().clone(),
            StoredCard::Unknown {
                id,
                title,
                width,
                height,
            } => {
                return Self {
                    id: id.clone(),
                    kind: DashboardCardKindDto::Unknown,
                    title: title.clone(),
                    width: *width,
                    height: *height,
                    chart: None,
                    source: None,
                    measures: Vec::new(),
                    group_by: None,
                    period: None,
                    filter: None,
                    text: None,
                    format: None,
                };
            }
        };
        let filter = DashboardFilterDto {
            book_id: card.book_id,
            category_id: card.category_id,
            stage_id: card.stage_id,
            card_id: card.card_id,
            with_pending: card.with_pending.then_some(true),
        };
        let has_filter = card.with_pending
            || [card.book_id, card.category_id, card.stage_id, card.card_id]
                .iter()
                .any(Option::is_some);
        Self {
            id: card.id,
            kind: match card.kind {
                CardKind::Numbers => DashboardCardKindDto::Numbers,
                CardKind::Formula => DashboardCardKindDto::Formula,
            },
            title: card.title,
            width: card.width,
            height: card.height,
            chart: card.chart.map(Into::into),
            source: card.source.map(Into::into),
            measures: card.measures.into_iter().map(Into::into).collect(),
            group_by: card.group_by.map(Into::into),
            period: card.period.map(|period| period.to_string()),
            filter: has_filter.then_some(filter),
            text: card.text,
            format: card.format.map(Into::into),
        }
    }
}

/// Never fails: what this version does not read is only that card.
pub fn stored(value: Value) -> StoredCard {
    let known = serde_json::from_value::<DashboardCardDto>(value.clone())
        .ok()
        .and_then(|card| card.into_data().ok())
        .and_then(|data| Card::new(data).ok());
    if let Some(card) = known {
        return StoredCard::Known(card);
    }
    let text = |key: &str| value[key].as_str().map(str::to_string);
    let number = |key: &str| {
        let number = value[key].as_u64();
        number
            .and_then(|number| u16::try_from(number).ok())
            .unwrap_or_default()
    };
    StoredCard::Unknown {
        id: text("id").unwrap_or_default(),
        title: text("title"),
        width: number("width").max(MIN_SIZE),
        height: number("height").max(MIN_SIZE),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_card_is_read_as_it_was_stored() {
        for card in [
            json!({ "id": "a", "kind": "numbers", "title": "Receitas", "width": 12,
                "height": 5, "chart": "bar", "source": "finance_results", "measures": ["income"],
                "group_by": "category", "period": "2026-05",
                "filter": { "book_id": Uuid::nil(), "with_pending": true } }),
            json!({ "id": "c", "kind": "numbers", "width": 6, "height": 4, "chart": "number",
                "source": "credit_card", "measures": ["to_pay"],
                "filter": { "book_id": Uuid::nil(), "card_id": Uuid::nil() } }),
            json!({ "id": "b", "kind": "formula", "width": 3, "height": 3,
                "text": "={a}*2", "format": "percent" }),
        ] {
            let read = stored(card.clone());
            assert!(matches!(read, StoredCard::Known(_)), "{card}");
            assert_eq!(json!(DashboardCardDto::from(&read)), card);
        }
    }

    #[test]
    fn a_card_of_a_newer_version_is_the_only_one_not_read() {
        let place = json!({ "id": "a", "width": 3, "height": 4 });
        let with = |extra: Value| {
            let mut card = place.clone();
            let extra = extra.as_object().unwrap().clone();
            card.as_object_mut().unwrap().extend(extra);
            card
        };
        for card in [
            with(json!({ "kind": "note", "body": "x" })),
            with(json!({ "kind": "formula", "text": "=1", "colour": "red" })),
            with(
                json!({ "kind": "numbers", "chart": "number", "source": "cards", "measures": ["count"] }),
            ),
        ] {
            let shown = json!(DashboardCardDto::from(&stored(card)));
            assert_eq!(shown, with(json!({ "kind": "unknown" })));
        }
        let nothing = stored(json!(null));
        assert!(matches!(nothing, StoredCard::Unknown { width: 3, .. }));
    }
}
