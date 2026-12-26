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
    pub today: Date,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookRow {
    /// The month, as 2026-12, or the id of the category.
    pub key: String,
    /// Only a category has one.
    pub name: Option<String>,
    /// None, and not zero, in a month before the first record of the whole book, and in one after the month of today
    /// where nothing that the measure counts is recorded.
    pub values: Vec<Option<i64>>,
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
    let today = Month::of(ask.today);
    let recorded = results
        .totals
        .iter()
        .filter(|total| total.totals.counted != 0);
    // A book that only has what is to come starts today.
    let start = recorded.map(|total| total.month.min(today)).min();
    let rows = ask.group_by.map(|grouping| match grouping {
        BookGrouping::Month => (0..=first.months_until(last))
            .map(|index| {
                let month = first.plus(index);
                let statement = results.month(month);
                let is_in_use = month <= today && start.is_none_or(|start| month >= start);
                let measures = ask.measures.iter();
                BookRow {
                    key: format!("{:04}-{:02}", month.year(), month.number()),
                    name: None,
                    values: measures
                        .map(|measure| {
                            (is_in_use || has_any(&statement, *measure, ask))
                                .then(|| value(&statement, *measure, ask))
                        })
                        .collect(),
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
            values: vec![Some(part(category.totals, ask))],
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

/// Income and expense of the same amount are a result of zero, and not an empty month.
fn has_any(statement: &Statement, measure: BookMeasure, ask: &BookAsk) -> bool {
    statement.categories().iter().any(|category| {
        let is_counted = match (measure, group_of(measure)) {
            (_, Some(group)) => {
                category.group == group
                    && ask.category_id.is_none_or(|id| id == category.category_id)
            }
            (BookMeasure::Balance, None) => true,
            (_, None) => matches!(category.group, EntryGroup::Income | EntryGroup::Expense),
        };
        is_counted && part(category.totals, ask) != 0
    })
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
            today: date!(2026 - 12 - 31),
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
            ("2026-01", &vec![Some(1_000), Some(0)])
        );
        assert_eq!(months[5].values, [Some(0), Some(0)]);
        assert_eq!(
            (months[11].key.as_str(), &months[11].values),
            ("2026-12", &vec![Some(200), Some(400)])
        );
        // The largest settled one first, and nothing of what is only pending.
        let categories: Vec<(String, Option<i64>)> = rows(4)
            .into_iter()
            .map(|row| (row.key, row.values[0]))
            .collect();
        assert_eq!(
            categories,
            [
                (rent.category_id.to_string(), Some(300)),
                (ads.category_id.to_string(), Some(100))
            ]
        );
        assert_refused_without_access!(scene, use_case, request());
    }

    #[test]
    fn a_month_to_come_has_no_value_until_something_is_recorded() {
        use BookMeasure::{Balance, Expense, Income, Result};
        let results = BookResults {
            totals: vec![
                total(2026, 5, EntryGroup::Income, 700, 700),
                total(2026, 10, EntryGroup::Income, 300, 300),
                total(2026, 10, EntryGroup::Expense, 300, 300),
                total(2026, 11, EntryGroup::Income, 500, 0),
                total(2026, 12, EntryGroup::Investment, 80, 80),
                total(2027, 2, EntryGroup::Income, 900, 900),
            ],
            ..BookResults::default()
        };
        let read = |ask: BookAsk| -> Vec<Vec<Option<i64>>> {
            let rows = numbers(&results, &ask).rows.unwrap();
            rows.into_iter().map(|row| row.values).collect()
        };
        let year = |today| BookAsk {
            today,
            ..ask(
                &[Income, Expense, Result, Balance],
                Some(BookGrouping::Month),
            )
        };

        let july = read(year(date!(2026 - 07 - 31)));
        let zeros = vec![Some(0); 4];
        assert_eq!(july[4], [Some(700), Some(0), Some(700), Some(700)]);
        assert_eq!(july[5], zeros, "a month that passed");
        assert_eq!(july[6], zeros, "the month of today");
        assert_eq!(july[7], [None; 4]);
        assert_eq!(july[9], [Some(300), Some(300), Some(0), Some(0)]);
        assert_eq!(july[10], [None; 4], "what is pending is not in this card");
        assert_eq!(july[11], [None, None, None, Some(-80)]);
        let with_pending = read(BookAsk {
            with_pending: true,
            ..year(date!(2026 - 07 - 31))
        });
        assert_eq!(with_pending[10], [Some(500), None, Some(500), Some(500)]);

        // The last day of a year and the first of the next one.
        let turn = |today| {
            read(BookAsk {
                from: date!(2026 - 12 - 01),
                to: date!(2027 - 02 - 28),
                ..year(today)
            })
        };
        let of_income = |rows: Vec<Vec<Option<i64>>>| -> Vec<Option<i64>> {
            rows.into_iter().map(|values| values[0]).collect()
        };
        let before = of_income(turn(date!(2026 - 12 - 31)));
        assert_eq!(before, [Some(0), None, Some(900)]);
        let after = of_income(turn(date!(2027 - 01 - 01)));
        assert_eq!(after, [Some(0), Some(0), Some(900)]);
    }

    #[test]
    fn a_month_before_the_first_record_of_the_book_has_no_value() {
        use BookMeasure::{Expense, Income};
        let book = |totals| BookResults {
            totals,
            ..BookResults::default()
        };
        let income = |year, month| total(year, month, EntryGroup::Income, 1_000, 1_000);
        let read = |results: &BookResults| -> Vec<Vec<Option<i64>>> {
            let ask = BookAsk {
                today: date!(2026 - 10 - 15),
                ..ask(&[Income, Expense], Some(BookGrouping::Month))
            };
            let rows = numbers(results, &ask).rows.unwrap();
            rows.into_iter().map(|row| row.values).collect()
        };
        let (nothing, zeros) = (vec![None; 2], vec![Some(0); 2]);
        let earned = vec![Some(1_000), Some(0)];

        // It starts in July, with an expense still pending, and August has nothing.
        let started = read(&book(vec![
            total(2026, 7, EntryGroup::Expense, 50, 0),
            income(2026, 9),
            income(2026, 10),
        ]));
        assert_eq!(started[..6], vec![nothing.clone(); 6]);
        assert_eq!(started[6..8], [zeros.clone(), zeros.clone()]);
        assert_eq!(started[8..10], [earned.clone(), earned.clone()]);
        assert_eq!(started[10..], [nothing.clone(), nothing.clone()]);

        // Another book has its own start.
        let other = read(&book(vec![income(2026, 3)]));
        assert_eq!(other[..2], [nothing.clone(), nothing.clone()]);
        assert_eq!((&other[2], &other[3]), (&earned, &zeros));

        let of_before = read(&book(vec![income(2025, 11), income(2026, 2)]));
        assert_eq!((&of_before[0], &of_before[1]), (&zeros, &earned));
        // What is cancelled counts nothing, and is no start.
        let cancelled = total(2026, 1, EntryGroup::Income, 0, 0);
        let only_to_come = read(&book(vec![cancelled, income(2026, 12)]));
        assert_eq!(only_to_come[8], nothing);
        assert_eq!(only_to_come[9], zeros, "the month of today");
        assert_eq!(only_to_come[11], [Some(1_000), None]);
        let empty = read(&book(Vec::new()));
        assert_eq!(empty[..10], vec![zeros; 10]);
        assert_eq!(empty[10..], vec![nothing; 2]);
    }
}
