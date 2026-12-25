use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::{EntryRepository, ReportRepository};
use crate::enterprise::entities::{BookResults, Statement, Totals};
use crate::enterprise::value_objects::{EntryGroup, Month};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookMeasure {
    Income,
    Expense,
    Result,
    /// Of the period alone, as "Saldo do mês" in the summary.
    Balance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookGrouping {
    Month,
    Category,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookAsk {
    pub measures: Vec<BookMeasure>,
    /// By category, only the first measure counts, and only income or expense has categories.
    pub group_by: Option<BookGrouping>,
    /// Whole months: from the month of this day.
    pub from: Date,
    pub to: Date,
    pub category_id: Option<Uuid>,
    pub with_pending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookRow {
    /// The month, as 2026-12, or the id of the category.
    pub key: String,
    /// Only a category has one.
    pub name: Option<String>,
    pub values: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookNumbers {
    /// One for each measure, in cents.
    pub totals: Vec<i64>,
    pub rows: Option<Vec<BookRow>>,
}

pub struct GetBookNumbersRequest {
    pub book_id: Uuid,
    pub asks: Vec<BookAsk>,
}

/// The numbers of the summary and of the cash flow, for the cards of a dashboard. One reading of the book serves all.
pub struct GetBookNumbersUseCase {
    book_access: BookAccess,
    report_repository: Arc<dyn ReportRepository>,
    entry_repository: Arc<dyn EntryRepository>,
}

impl GetBookNumbersUseCase {
    pub fn new(
        book_access: BookAccess,
        report_repository: Arc<dyn ReportRepository>,
        entry_repository: Arc<dyn EntryRepository>,
    ) -> Self {
        Self {
            book_access,
            report_repository,
            entry_repository,
        }
    }

    /// One answer for each ask, in order: none when its category is not of this book.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetBookNumbersRequest,
    ) -> Result<Vec<Option<BookNumbers>>, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let (workspace_id, book_id) = (actor.workspace_id(), book.id());
        let results = self
            .report_repository
            .results(workspace_id, book_id)
            .await?;
        let has_entries = |id: Uuid| results.totals.iter().any(|total| total.category_id == id);
        let mut categories = request.asks.iter().filter_map(|ask| ask.category_id);
        // One without entries is still of the book, and its number is zero.
        let catalog = match categories.any(|id| !has_entries(id)) {
            true => Some(self.entry_repository.catalog(workspace_id, book_id).await?),
            false => None,
        };
        let is_known = |id: Uuid| {
            has_entries(id)
                || catalog
                    .as_ref()
                    .is_some_and(|catalog| catalog.category(id).is_some())
        };
        let asks = request.asks.iter();
        Ok(asks
            .map(|ask| {
                ask.category_id
                    .is_none_or(is_known)
                    .then(|| numbers(&results, ask))
            })
            .collect())
    }
}

fn numbers(results: &BookResults, ask: &BookAsk) -> BookNumbers {
    let (first, last) = (Month::of(ask.from), Month::of(ask.to));
    let period = results.period(first, last);
    let values = |statement: &Statement| -> Vec<i64> {
        let measures = ask.measures.iter();
        measures
            .map(|measure| value(statement, *measure, ask))
            .collect()
    };
    let rows = ask.group_by.map(|grouping| match grouping {
        BookGrouping::Month => (0..=first.months_until(last))
            .map(|index| {
                let month = first.plus(index);
                BookRow {
                    key: format!("{:04}-{:02}", month.year(), month.number()),
                    name: None,
                    values: values(&results.month(month)),
                }
            })
            .collect(),
        BookGrouping::Category => by_category(&period, ask),
    });
    BookNumbers {
        totals: values(&period),
        rows,
    }
}

fn by_category(period: &Statement, ask: &BookAsk) -> Vec<BookRow> {
    let group = ask.measures.first().and_then(|measure| group_of(*measure));
    let mut rows: Vec<BookRow> = period
        .categories()
        .iter()
        .filter(|category| {
            Some(category.group) == group
                && ask.category_id.is_none_or(|id| id == category.category_id)
                && part(category.totals, ask) != 0
        })
        .map(|category| BookRow {
            key: category.category_id.to_string(),
            name: Some(category.name.clone()),
            values: vec![part(category.totals, ask)],
        })
        .collect();
    // They come ordered by what is counted, which is not the order of what is settled.
    rows.sort_by_key(|row| std::cmp::Reverse(row.values[0]));
    rows
}

fn value(statement: &Statement, measure: BookMeasure, ask: &BookAsk) -> i64 {
    let totals = match (measure, group_of(measure)) {
        (_, Some(group)) => match ask.category_id {
            Some(id) => statement
                .categories()
                .iter()
                .find(|category| (category.category_id, category.group) == (id, group))
                .map(|category| category.totals)
                .unwrap_or_default(),
            None => statement.group(group),
        },
        (BookMeasure::Balance, None) => statement.balance(),
        (_, None) => statement.result(),
    };
    part(totals, ask)
}

fn group_of(measure: BookMeasure) -> Option<EntryGroup> {
    match measure {
        BookMeasure::Income => Some(EntryGroup::Income),
        BookMeasure::Expense => Some(EntryGroup::Expense),
        BookMeasure::Result | BookMeasure::Balance => None,
    }
}

fn part(totals: Totals, ask: &BookAsk) -> i64 {
    if ask.with_pending {
        totals.counted
    } else {
        totals.settled
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::super::test_scene::{assert_refused_without_access, scene, total};
    use super::*;
    use crate::application::repositories::fakes::InMemoryEntryRepository;
    use crate::test_support::Catalog;

    fn ask(measures: &[BookMeasure], group_by: Option<BookGrouping>) -> BookAsk {
        BookAsk {
            measures: measures.to_vec(),
            group_by,
            from: date!(2026 - 01 - 01),
            to: date!(2026 - 12 - 31),
            category_id: None,
            with_pending: false,
        }
    }

    #[tokio::test]
    async fn the_numbers_are_the_ones_of_the_summary() {
        use BookMeasure::{Balance, Expense, Income, Result};
        let scene = scene();
        let catalog = Catalog::for_book(scene.ana.workspace_id(), scene.book_id);
        let rent = total(2026, 12, EntryGroup::Expense, 300, 300);
        let ads = total(2026, 12, EntryGroup::Expense, 400, 100);
        let pending = total(2026, 12, EntryGroup::Expense, 50, 0);
        for total in [
            rent.clone(),
            ads.clone(),
            pending,
            total(2025, 12, EntryGroup::Income, 9_000, 9_000),
            total(2026, 1, EntryGroup::Income, 1_000, 1_000),
            total(2026, 12, EntryGroup::Income, 500, 200),
            total(2026, 12, EntryGroup::Investment, 70, 70),
        ] {
            scene.reports.add_total(scene.book_id, total);
        }
        let use_case = GetBookNumbersUseCase::new(
            scene.access.clone(),
            scene.reports.clone(),
            Arc::new(InMemoryEntryRepository::with([catalog.book.clone()])),
        );
        let all = [Income, Expense, Result, Balance];
        let of_category = |id| BookAsk {
            category_id: Some(id),
            ..ask(&[Expense], None)
        };
        let request = || GetBookNumbersRequest {
            book_id: scene.book_id,
            asks: vec![
                ask(&all, None),
                BookAsk {
                    with_pending: true,
                    ..ask(&all, None)
                },
                BookAsk {
                    from: date!(2026 - 12 - 01),
                    ..ask(&[Income], None)
                },
                ask(&[Income, Expense], Some(BookGrouping::Month)),
                ask(&[Expense], Some(BookGrouping::Category)),
                of_category(ads.category_id),
                of_category(catalog.category(EntryGroup::Expense)),
                of_category(Uuid::now_v7()),
            ],
        };
        let numbers = use_case.handle(&scene.ana, request()).await.unwrap();
        let totals: Vec<Option<Vec<i64>>> = numbers
            .iter()
            .map(|numbers| numbers.as_ref().map(|numbers| numbers.totals.clone()))
            .collect();
        assert_eq!(
            totals,
            [
                Some(vec![1_200, 400, 800, 730]),
                Some(vec![1_500, 750, 750, 680]),
                Some(vec![200]),
                Some(vec![1_200, 400]),
                Some(vec![400]),
                Some(vec![100]),
                Some(vec![0]),
                None,
            ]
        );
        let rows = |place: usize| {
            let numbers = numbers[place].as_ref().unwrap();
            numbers.rows.clone().unwrap()
        };
        let months = rows(3);
        assert_eq!(months.len(), 12);
        assert_eq!(
            (months[0].key.as_str(), &months[0].values),
            ("2026-01", &vec![1_000, 0])
        );
        assert_eq!(months[5].values, [0, 0]);
        assert_eq!(
            (months[11].key.as_str(), &months[11].values),
            ("2026-12", &vec![200, 400])
        );
        // The largest settled one first, and nothing of what is only pending.
        let categories: Vec<(String, i64)> = rows(4)
            .into_iter()
            .map(|row| (row.key, row.values[0]))
            .collect();
        assert_eq!(
            categories,
            [
                (rent.category_id.to_string(), 300),
                (ads.category_id.to_string(), 100)
            ]
        );
        assert_refused_without_access!(scene, use_case, request());
    }
}
