use shared_kernel::{UseCaseError, without_invisible};
use uuid::Uuid;

use super::formula::written_length;
use super::one_line;
use crate::enterprise::value_objects::{
    CardKind, Chart, Format, Grouping, Measure, Period, Source,
};

/// In steps of the grid, which has 12 columns. Small steps, so that a card follows the hand that drags its edge.
pub const MIN_SIZE: u16 = 3;
const MAX_SIZE: u16 = 12;
const MAX_MEASURES: usize = 2;
const MAX_ID: usize = 36;
const MAX_TITLE: usize = 60;
const MAX_FORMULA: usize = 1_000;
/// With the ids whole.
const MAX_STORED_FORMULA: usize = 4_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardData {
    pub id: String,
    pub kind: CardKind,
    pub title: Option<String>,
    pub width: u16,
    pub height: u16,
    pub chart: Option<Chart>,
    pub source: Option<Source>,
    /// The second one, if any, is of the same unit: income and expense by month.
    pub measures: Vec<Measure>,
    pub group_by: Option<Grouping>,
    pub period: Option<Period>,
    pub book_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub stage_id: Option<Uuid>,
    /// A credit card of the book.
    pub card_id: Option<Uuid>,
    /// Counts also what is not settled yet.
    pub with_pending: bool,
    pub text: Option<String>,
    pub format: Option<Format>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card(CardData);

/// A newer version may have stored what this one does not read. Only that card is lost to the person, not the dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredCard {
    Known(Card),
    Unknown {
        id: String,
        title: Option<String>,
        width: u16,
        height: u16,
    },
}

#[derive(PartialEq, Eq)]
enum Asks {
    Nothing,
    MayHavePeriod,
    Period,
    OneMonth,
}

struct Offer {
    measures: &'static [Measure],
    groups: &'static [Grouping],
    period: Asks,
}

fn offer(source: Source) -> Offer {
    use Measure::{
        Available, Balance, Count, Expense, Fee, Income, Late, ToPay, ToReceive, ToTransfer, Value,
    };
    let (measures, groups, period): (&[Measure], &[Grouping], Asks) = match source {
        Source::FinanceResults => (
            &[Income, Expense, Measure::Result, Balance],
            &[Grouping::Month, Grouping::Category],
            Asks::Period,
        ),
        Source::OpenDeals => (&[Count, Value], &[Grouping::Stage], Asks::Nothing),
        Source::ClosedDeals => (&[Count, Value], &[Grouping::Month], Asks::Period),
        // Without a period it also counts the ones lost before the day of the loss was kept.
        Source::LostDeals => (
            &[Count, Value],
            &[Grouping::Reason, Grouping::Month],
            Asks::MayHavePeriod,
        ),
        Source::Customers => (
            &[Count],
            &[Grouping::Origin, Grouping::Month],
            Asks::MayHavePeriod,
        ),
        Source::Properties => (
            &[Count],
            &[
                Grouping::Status,
                Grouping::Purpose,
                Grouping::PropertyCategory,
            ],
            Asks::Nothing,
        ),
        Source::RentalMonth => (&[ToReceive, Late, ToTransfer, Fee], &[], Asks::OneMonth),
        Source::CreditCard => (&[ToPay, Available], &[], Asks::Nothing),
    };
    Offer {
        measures,
        groups,
        period,
    }
}

impl Card {
    /// The error names only the field: a title and a formula are words of the person.
    pub fn new(mut data: CardData) -> Result<Self, UseCaseError> {
        let is_an_id = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        require(
            (1..=MAX_ID).contains(&data.id.len()) && data.id.bytes().all(is_an_id),
            "id",
            "Código de cartão inválido.",
        )?;
        data.title = data
            .title
            .map(|title| one_line(&title))
            .filter(|title| !title.is_empty());
        let title = data.title.as_deref().unwrap_or_default();
        require(
            title.chars().count() <= MAX_TITLE,
            "title",
            "Use até 60 caracteres no título.",
        )?;
        require(
            (MIN_SIZE..=MAX_SIZE).contains(&data.width),
            "width",
            "Escolha uma largura de 3 a 12.",
        )?;
        require(
            (MIN_SIZE..=MAX_SIZE).contains(&data.height),
            "height",
            "Escolha uma altura de 3 a 12.",
        )?;
        match data.kind {
            CardKind::Numbers => check_numbers(&data)?,
            CardKind::Formula => check_formula(&mut data)?,
        }
        Ok(Self(data))
    }

    pub fn data(&self) -> &CardData {
        &self.0
    }

    pub fn into_data(self) -> CardData {
        self.0
    }

    pub fn formula(&self) -> Option<&str> {
        self.0.text.as_deref()
    }
}

fn check_numbers(data: &CardData) -> Result<(), UseCaseError> {
    let is_empty = data.text.is_none() && data.format.is_none();
    require(is_empty, "text", "Só um cartão de fórmula tem fórmula.")?;
    let Some(source) = data.source else {
        return Err(UseCaseError::validation(
            "source",
            "Escolha o que o cartão mostra.",
        ));
    };
    let offer = offer(source);
    let are_offered = (1..=MAX_MEASURES).contains(&data.measures.len())
        && data
            .measures
            .iter()
            .all(|measure| offer.measures.contains(measure));
    require(
        are_offered,
        "measures",
        "Escolha uma medida que existe para estes dados.",
    )?;
    let is_a_pair = data.measures.len() == 2;
    let pair_fits = !is_a_pair
        || data.measures[0] != data.measures[1]
            && !data.measures.contains(&Measure::Count)
            && data.group_by.is_some();
    require(
        pair_fits,
        "measures",
        "Estas duas medidas não cabem no mesmo cartão.",
    )?;
    let is_of_a_category =
        !is_a_pair && matches!(data.measures[..], [Measure::Income | Measure::Expense]);
    let is_offered = data.group_by.is_none_or(|group| {
        offer.groups.contains(&group) && (group != Grouping::Category || is_of_a_category)
    });
    require(
        is_offered,
        "group_by",
        "Estes dados não podem ser separados assim.",
    )?;
    let fits = match (offer.period, data.period) {
        (Asks::Nothing, period) => period.is_none(),
        (Asks::MayHavePeriod, period) => period.is_some() || data.group_by != Some(Grouping::Month),
        (Asks::Period, period) => period.is_some(),
        (Asks::OneMonth, period) => period.is_some_and(Period::is_one_month),
    };
    require(
        fits,
        "period",
        "Escolha um período que vale para estes dados.",
    )?;
    let chart = match data.group_by {
        None => data.chart == Some(Chart::Number),
        Some(_) => data
            .chart
            .is_some_and(|chart| !(is_a_pair && matches!(chart, Chart::Number | Chart::Donut))),
    };
    require(
        chart,
        "chart",
        "Escolha um gráfico que serve para este cartão.",
    )?;

    let is_finance = source == Source::FinanceResults;
    let is_credit_card = source == Source::CreditCard;
    require(
        data.book_id.is_some() == (is_finance || is_credit_card),
        "filter.book_id",
        "Escolha um livro do Financeiro.",
    )?;
    require(
        data.card_id.is_some() == is_credit_card,
        "filter.card_id",
        "Escolha um cartão de crédito.",
    )?;
    require(
        data.category_id.is_none() || is_finance && is_of_a_category,
        "filter.category_id",
        "Estes dados não têm categoria.",
    )?;
    require(
        data.stage_id.is_none() || source == Source::OpenDeals,
        "filter.stage_id",
        "Estes dados não têm etapa.",
    )?;
    require(
        !data.with_pending || is_finance,
        "filter.with_pending",
        "Estes dados não têm valores pendentes.",
    )
}

fn check_formula(data: &mut CardData) -> Result<(), UseCaseError> {
    let has_numbers = data.source.is_some()
        || !data.measures.is_empty()
        || data.group_by.is_some()
        || data.period.is_some()
        || data.chart.is_some()
        || data.book_id.is_some()
        || data.category_id.is_some()
        || data.stage_id.is_some()
        || data.card_id.is_some()
        || data.with_pending;
    require(!has_numbers, "source", "Um cartão de fórmula não lê dados.")?;
    let text = without_invisible(data.text.as_deref().unwrap_or_default());
    require(!text.trim().is_empty(), "text", "Escreva uma fórmula.")?;
    require(
        written_length(&text) <= MAX_FORMULA && text.chars().count() <= MAX_STORED_FORMULA,
        "text",
        "Fórmula longa demais: o máximo é 1.000 caracteres.",
    )?;
    data.text = Some(text);
    Ok(())
}

fn require(holds: bool, field: &str, message: &str) -> Result<(), UseCaseError> {
    if holds {
        Ok(())
    } else {
        Err(UseCaseError::validation(field, message))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn numbers(id: &str) -> CardData {
        CardData {
            id: id.into(),
            kind: CardKind::Numbers,
            title: None,
            width: 6,
            height: 4,
            chart: Some(Chart::Number),
            source: Some(Source::OpenDeals),
            measures: vec![Measure::Count],
            group_by: None,
            period: None,
            book_id: None,
            category_id: None,
            stage_id: None,
            card_id: None,
            with_pending: false,
            text: None,
            format: None,
        }
    }

    pub fn formula(id: &str, text: &str) -> CardData {
        CardData {
            kind: CardKind::Formula,
            chart: None,
            source: None,
            measures: Vec::new(),
            text: Some(text.into()),
            ..numbers(id)
        }
    }

    pub fn finance(id: &str) -> CardData {
        CardData {
            source: Some(Source::FinanceResults),
            measures: vec![Measure::Income],
            period: Some(Period::ThisMonth),
            book_id: Some(Uuid::nil()),
            ..numbers(id)
        }
    }

    fn credit_card(id: &str) -> CardData {
        CardData {
            source: Some(Source::CreditCard),
            measures: vec![Measure::ToPay],
            book_id: Some(Uuid::nil()),
            card_id: Some(Uuid::nil()),
            ..numbers(id)
        }
    }

    fn refused(data: CardData) -> Option<String> {
        match Card::new(data) {
            Err(UseCaseError::Validation { field, .. }) => field,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_source_takes_only_what_it_has() {
        let id = Some(Uuid::nil());
        let good = [
            numbers("a"),
            CardData {
                stage_id: id,
                ..numbers("a")
            },
            CardData {
                category_id: id,
                with_pending: true,
                ..finance("a")
            },
            CardData {
                group_by: Some(Grouping::Category),
                chart: Some(Chart::Donut),
                ..finance("a")
            },
            CardData {
                measures: vec![Measure::Income, Measure::Expense],
                group_by: Some(Grouping::Month),
                chart: Some(Chart::Bar),
                ..finance("a")
            },
            CardData {
                source: Some(Source::LostDeals),
                ..numbers("a")
            },
            CardData {
                source: Some(Source::RentalMonth),
                measures: vec![Measure::Late],
                period: Some(Period::LastMonth),
                ..numbers("a")
            },
            credit_card("a"),
            CardData {
                measures: vec![Measure::Available],
                ..credit_card("a")
            },
        ];
        for data in good {
            Card::new(data).unwrap();
        }
        let month = Some(Grouping::Month);
        let bad = [
            (
                "source",
                CardData {
                    source: None,
                    ..numbers("a")
                },
            ),
            (
                "measures",
                CardData {
                    measures: vec![Measure::Fee],
                    ..numbers("a")
                },
            ),
            (
                "measures",
                CardData {
                    measures: Vec::new(),
                    ..numbers("a")
                },
            ),
            (
                "measures",
                CardData {
                    measures: vec![Measure::Income, Measure::Expense],
                    ..finance("a")
                },
            ),
            (
                "measures",
                CardData {
                    measures: vec![Measure::Count, Measure::Value],
                    group_by: Some(Grouping::Stage),
                    chart: Some(Chart::Bar),
                    ..numbers("a")
                },
            ),
            (
                "group_by",
                CardData {
                    measures: vec![Measure::Income, Measure::Expense],
                    group_by: Some(Grouping::Category),
                    chart: Some(Chart::Bar),
                    ..finance("a")
                },
            ),
            (
                "chart",
                CardData {
                    measures: vec![Measure::Income, Measure::Expense],
                    group_by: month,
                    chart: Some(Chart::Donut),
                    ..finance("a")
                },
            ),
            (
                "group_by",
                CardData {
                    group_by: month,
                    ..numbers("a")
                },
            ),
            (
                "group_by",
                CardData {
                    measures: vec![Measure::Balance],
                    group_by: Some(Grouping::Category),
                    ..finance("a")
                },
            ),
            (
                "period",
                CardData {
                    period: Some(Period::ThisYear),
                    ..numbers("a")
                },
            ),
            (
                "period",
                CardData {
                    period: None,
                    ..finance("a")
                },
            ),
            (
                "period",
                CardData {
                    source: Some(Source::Customers),
                    group_by: month,
                    ..numbers("a")
                },
            ),
            (
                "period",
                CardData {
                    source: Some(Source::RentalMonth),
                    measures: vec![Measure::Late],
                    period: Some(Period::ThisYear),
                    ..numbers("a")
                },
            ),
            (
                "chart",
                CardData {
                    chart: Some(Chart::Bar),
                    ..numbers("a")
                },
            ),
            (
                "chart",
                CardData {
                    chart: None,
                    ..numbers("a")
                },
            ),
            (
                "filter.book_id",
                CardData {
                    book_id: None,
                    ..finance("a")
                },
            ),
            (
                "filter.book_id",
                CardData {
                    book_id: id,
                    ..numbers("a")
                },
            ),
            (
                "filter.category_id",
                CardData {
                    category_id: id,
                    ..numbers("a")
                },
            ),
            (
                "filter.stage_id",
                CardData {
                    stage_id: id,
                    ..finance("a")
                },
            ),
            (
                "filter.with_pending",
                CardData {
                    with_pending: true,
                    ..numbers("a")
                },
            ),
            (
                "text",
                CardData {
                    text: Some("=1".into()),
                    ..numbers("a")
                },
            ),
            (
                "measures",
                CardData {
                    measures: vec![Measure::ToPay, Measure::Available],
                    ..credit_card("a")
                },
            ),
            (
                "group_by",
                CardData {
                    group_by: month,
                    chart: Some(Chart::Bar),
                    ..credit_card("a")
                },
            ),
            (
                "period",
                CardData {
                    period: Some(Period::ThisMonth),
                    ..credit_card("a")
                },
            ),
            (
                "filter.book_id",
                CardData {
                    book_id: None,
                    ..credit_card("a")
                },
            ),
            (
                "filter.card_id",
                CardData {
                    card_id: None,
                    ..credit_card("a")
                },
            ),
            (
                "filter.card_id",
                CardData {
                    card_id: id,
                    ..finance("a")
                },
            ),
            (
                "filter.with_pending",
                CardData {
                    with_pending: true,
                    ..credit_card("a")
                },
            ),
        ];
        for (field, data) in bad {
            assert_eq!(refused(data).as_deref(), Some(field));
        }
    }

    #[test]
    fn a_card_fits_the_grid_and_its_words_have_a_limit() {
        let sized = |width, height| CardData {
            width,
            height,
            ..numbers("a")
        };
        Card::new(sized(3, 3)).unwrap();
        Card::new(sized(12, 12)).unwrap();
        for (field, data) in [
            ("width", sized(2, 3)),
            ("width", sized(13, 3)),
            ("height", sized(3, 2)),
            ("height", sized(3, 13)),
        ] {
            assert_eq!(refused(data).as_deref(), Some(field));
        }
        for id in ["", "a b", "á", "{a}", &"a".repeat(37)] {
            assert_eq!(refused(numbers(id)).as_deref(), Some("id"), "{id}");
        }
        let titled = |title: String| CardData {
            title: Some(title),
            ..numbers("a")
        };
        let card = Card::new(titled(format!("  {}\u{200b} ", "é".repeat(60)))).unwrap();
        assert_eq!(card.data().title, Some("é".repeat(60)));
        assert_eq!(Card::new(titled(" ".into())).unwrap().data().title, None);
        assert_eq!(refused(titled("é".repeat(61))).as_deref(), Some("title"));

        Card::new(formula("a", &"é".repeat(1_000))).unwrap();
        for data in [formula("a", " "), formula("a", &"é".repeat(1_001))] {
            assert_eq!(refused(data).as_deref(), Some("text"));
        }
        let thirty = |spaces| {
            let ids: Vec<String> = (0..30).map(|place| format!("{{card-{place}}}")).collect();
            formula("a", &format!("={}{}", " ".repeat(spaces), ids.join("+")))
        };
        Card::new(thirty(940)).unwrap();
        assert_eq!(refused(thirty(941)).as_deref(), Some("text"));
        let long_ids = formula("a", &format!("{{{}}}", "a".repeat(36)).repeat(106));
        assert_eq!(refused(long_ids).as_deref(), Some("text"));
        let reads = CardData {
            source: Some(Source::OpenDeals),
            ..formula("a", "=1")
        };
        assert_eq!(refused(reads).as_deref(), Some("source"));
    }
}
