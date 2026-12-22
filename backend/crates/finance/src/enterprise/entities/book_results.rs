use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use uuid::Uuid;

use super::OpeningBalance;
use crate::enterprise::value_objects::{EntryGroup, Month, OpeningSource};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Totals {
    pub counted: i64,
    pub settled: i64,
}

impl Totals {
    fn plus(self, other: Self) -> Self {
        Self {
            counted: self.counted + other.counted,
            settled: self.settled + other.settled,
        }
    }

    fn minus(self, other: Self) -> Self {
        Self {
            counted: self.counted - other.counted,
            settled: self.settled - other.settled,
        }
    }
}

#[derive(Clone)]
pub struct MonthTotal {
    pub month: Month,
    pub category_id: Uuid,
    pub category_name: String,
    pub group: EntryGroup,
    pub totals: Totals,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct CategoryTotal {
    pub category_id: Uuid,
    pub name: String,
    pub group: EntryGroup,
    pub totals: Totals,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct OpeningInUse {
    pub year: i32,
    pub source: OpeningSource,
    pub amount: Totals,
    pub version: Option<i32>,
}

pub struct Statement {
    categories: Vec<CategoryTotal>,
    accumulated: Totals,
}

impl Statement {
    pub fn categories(&self) -> &[CategoryTotal] {
        &self.categories
    }

    pub fn group(&self, group: EntryGroup) -> Totals {
        self.categories
            .iter()
            .filter(|category| category.group == group)
            .fold(Totals::default(), |sum, category| sum.plus(category.totals))
    }

    pub fn result(&self) -> Totals {
        self.group(EntryGroup::Income)
            .minus(self.group(EntryGroup::Expense))
    }

    pub fn balance(&self) -> Totals {
        let categories = self.categories.iter();
        balance(categories.map(|category| (category.group, category.totals)))
    }

    pub fn accumulated(&self) -> Totals {
        self.accumulated
    }
}

fn balance(groups: impl Iterator<Item = (EntryGroup, Totals)>) -> Totals {
    groups.fold(Totals::default(), |balance, (group, totals)| {
        if group.brings_money_in() {
            balance.plus(totals)
        } else {
            balance.minus(totals)
        }
    })
}

#[derive(Clone, Default)]
pub struct BookResults {
    pub has_entries: bool,
    pub opening_balances: Vec<OpeningBalance>,
    pub totals: Vec<MonthTotal>,
}

impl BookResults {
    pub fn typed(&self, year: i32) -> Option<&OpeningBalance> {
        self.opening_balances
            .iter()
            .find(|opening| opening.data().year == year)
    }

    pub fn opening(&self, year: i32) -> OpeningInUse {
        let typed = self
            .opening_balances
            .iter()
            .filter(|opening| opening.data().year <= year)
            .max_by_key(|opening| opening.data().year);
        let since = typed.map(|opening| opening.data().year);
        let start = typed.map_or(0, |opening| opening.data().amount_cents);
        let start = Totals {
            counted: start,
            settled: start,
        };
        let mut before = self
            .totals
            .iter()
            .filter(|total| {
                let entry_year = total.month.year();
                entry_year < year && since.is_none_or(|since| entry_year >= since)
            })
            .map(|total| (total.group, total.totals))
            .peekable();
        let source = if since == Some(year) {
            OpeningSource::Typed
        } else if since.is_some() || before.peek().is_some() {
            OpeningSource::Carried
        } else {
            OpeningSource::Zero
        };
        OpeningInUse {
            year,
            source,
            amount: start.plus(balance(before)),
            version: self.typed(year).map(OpeningBalance::version),
        }
    }

    pub fn openings(&self, current_year: i32) -> Vec<OpeningInUse> {
        let years: BTreeSet<i32> = self
            .totals
            .iter()
            .map(|total| total.month.year())
            .chain(self.opening_balances.iter().map(|typed| typed.data().year))
            .chain([current_year])
            .collect();
        years
            .into_iter()
            .rev()
            .map(|year| self.opening(year))
            .collect()
    }

    pub fn month(&self, month: Month) -> Statement {
        self.statement(month, month)
    }

    pub fn year_of(&self, month: Month) -> Statement {
        let january = january_of(month);
        self.statement(january, january.plus(11))
    }

    fn statement(&self, first: Month, last: Month) -> Statement {
        let since_january = self.between(january_of(last), last);
        let since_january = balance(since_january.map(|total| (total.group, total.totals)));
        Statement {
            categories: categories(self.between(first, last)),
            accumulated: self.opening(last.year()).amount.plus(since_january),
        }
    }

    fn between(&self, first: Month, last: Month) -> impl Iterator<Item = &MonthTotal> {
        self.totals
            .iter()
            .filter(move |total| (first..=last).contains(&total.month))
    }
}

fn january_of(month: Month) -> Month {
    month.plus(1 - i32::from(month.number()))
}

fn categories<'a>(months: impl Iterator<Item = &'a MonthTotal>) -> Vec<CategoryTotal> {
    let mut by_id: HashMap<Uuid, CategoryTotal> = HashMap::new();
    for month in months {
        let category = by_id
            .entry(month.category_id)
            .or_insert_with(|| CategoryTotal {
                category_id: month.category_id,
                name: month.category_name.clone(),
                group: month.group,
                totals: Totals::default(),
            });
        category.totals = category.totals.plus(month.totals);
    }
    let mut categories: Vec<CategoryTotal> = by_id.into_values().collect();
    categories.sort_by_cached_key(|category| {
        let largest_first = Reverse(category.totals.counted);
        (
            largest_first,
            category.name.to_lowercase(),
            category.category_id,
        )
    });
    categories
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::OpeningBalanceData;

    fn total(year: i32, month: u8, group: EntryGroup, counted: i64, settled: i64) -> MonthTotal {
        MonthTotal {
            month: Month::new(year, month).unwrap(),
            category_id: Uuid::now_v7(),
            category_name: group.as_str().into(),
            group,
            totals: Totals { counted, settled },
        }
    }

    fn typed(year: i32, amount_cents: i64) -> OpeningBalance {
        let data = OpeningBalanceData { year, amount_cents };
        OpeningBalance::new(Uuid::now_v7(), Uuid::now_v7(), data).unwrap()
    }

    fn opening(results: &BookResults, year: i32) -> (OpeningSource, i64, i64) {
        let opening = results.opening(year);
        assert_eq!(opening.year, year);
        assert_eq!(
            opening.version.is_some(),
            opening.source == OpeningSource::Typed
        );
        (
            opening.source,
            opening.amount.counted,
            opening.amount.settled,
        )
    }

    #[test]
    fn an_opening_balance_is_typed_or_carried_from_the_last_typed_year_or_zero() {
        let mut results = BookResults {
            has_entries: true,
            opening_balances: vec![],
            totals: vec![
                total(2022, 5, EntryGroup::Income, 1_000, 700),
                total(2024, 12, EntryGroup::Expense, 300, 0),
            ],
        };
        assert_eq!(opening(&results, 2022), (OpeningSource::Zero, 0, 0));
        assert_eq!(
            opening(&results, 2023),
            (OpeningSource::Carried, 1_000, 700)
        );
        assert_eq!(opening(&results, 2026), (OpeningSource::Carried, 700, 700));

        results.opening_balances = vec![typed(2024, -50), typed(2021, 10)];
        assert_eq!(opening(&results, 2020), (OpeningSource::Zero, 0, 0));
        assert_eq!(opening(&results, 2022), (OpeningSource::Carried, 10, 10));
        assert_eq!(
            opening(&results, 2023),
            (OpeningSource::Carried, 1_010, 710)
        );
        assert_eq!(opening(&results, 2024), (OpeningSource::Typed, -50, -50));
        assert_eq!(opening(&results, 2025), (OpeningSource::Carried, -350, -50));
        let years: Vec<i32> = results.openings(2026).iter().map(|row| row.year).collect();
        assert_eq!(years, [2026, 2024, 2022, 2021]);
    }

    #[test]
    fn each_group_enters_the_balance_with_its_sign_and_only_two_enter_the_result() {
        let totals = EntryGroup::ALL
            .iter()
            .zip([100_000, 10_000, 1_000, 100, 10, 1])
            .map(|(group, cents)| total(2025, 3, *group, cents, 0))
            .collect();
        let results = BookResults {
            has_entries: true,
            opening_balances: vec![],
            totals,
        };
        let march = Month::new(2025, 3).unwrap();
        for statement in [results.month(march), results.year_of(march)] {
            assert_eq!(statement.result().counted, 90_000);
            assert_eq!(statement.balance().counted, 89_109);
            assert_eq!(statement.accumulated().counted, 89_109);
            assert_eq!(statement.balance().settled, 0);
        }
        assert_eq!(results.month(march.plus(-1)).accumulated().counted, 0);
        let april = results.month(march.plus(1));
        assert_eq!(april.balance().counted, 0);
        assert_eq!(april.accumulated().counted, 89_109);
    }
}
