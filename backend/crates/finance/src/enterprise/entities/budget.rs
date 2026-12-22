use std::collections::BTreeMap;

use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{BookRecord, BookRecordData, Totals};
use crate::enterprise::value_objects::{Amount, BudgetStatus, Month, cut_percentage, text};

pub type Budget = BookRecord<BudgetData>;

#[derive(Clone, PartialEq, Eq)]
pub struct BudgetData {
    pub category_id: Uuid,
    pub external_reference: Option<String>,
    pub amounts: BTreeMap<Month, Option<Amount>>,
}

impl BookRecordData for BudgetData {
    fn validated(self) -> Result<Self, UseCaseError> {
        Ok(Self {
            external_reference: text::optional(
                "external_reference",
                self.external_reference.as_deref(),
                text::EXTERNAL_REFERENCE_MAX,
            )?,
            ..self
        })
    }
}

impl BudgetData {
    pub fn in_force(&self, month: Month) -> Option<Amount> {
        let mut started = self.amounts.range(..=month);
        started.next_back().and_then(|(_, amount)| *amount)
    }

    pub fn next_change(&self, month: Month) -> Option<Month> {
        let mut later = self.amounts.range(month.plus(1)..);
        later.next().map(|(start, _)| *start)
    }

    pub fn starting(mut self, month: Month, amount: Amount) -> Self {
        self.amounts.insert(month, Some(amount));
        self
    }

    pub fn ended(mut self, month: Month) -> Self {
        self.amounts.retain(|start, _| *start < month);
        if self.in_force(month).is_some() {
            self.amounts.insert(month, None);
        }
        self
    }
}

impl Budget {
    pub fn changed(&self, data: BudgetData) -> Result<Self, UseCaseError> {
        Ok(Self::restore(
            self.id(),
            self.workspace_id(),
            self.book_id(),
            data.validated()?,
            self.version() + 1,
            false,
        ))
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct CategorySpending {
    pub category_id: Uuid,
    pub name: String,
    pub is_category_removed: bool,
    pub totals: Totals,
}

#[derive(Clone)]
pub struct BudgetUse {
    pub budget: Budget,
    pub limit: Amount,
    pub next_change: Option<Month>,
    pub spending: CategorySpending,
}

impl BudgetUse {
    pub fn status(&self) -> BudgetStatus {
        let spent = i128::from(self.spending.totals.counted) * 100;
        let limit = i128::from(self.limit.cents());
        if spent < limit * 80 {
            BudgetStatus::WithinLimit
        } else if spent <= limit * 100 {
            BudgetStatus::Attention
        } else {
            BudgetStatus::Exceeded
        }
    }

    pub fn percentage(&self) -> Decimal {
        cut_percentage(self.spending.totals.counted, self.limit.cents())
    }

    pub fn remaining(&self) -> i64 {
        self.limit.cents() - self.spending.totals.counted
    }
}

pub struct BudgetMonth {
    pub budgets: Vec<BudgetUse>,
    pub without_budget: Vec<CategorySpending>,
}

impl BudgetMonth {
    pub fn new(month: Month, budgets: &[Budget], spending: Vec<CategorySpending>) -> Self {
        let mut in_use = Vec::new();
        let mut without_budget = Vec::new();
        for spending in spending {
            let budget = budgets
                .iter()
                .find(|budget| budget.data().category_id == spending.category_id);
            let limit = budget.and_then(|budget| budget.data().in_force(month));
            match (budget, limit) {
                (Some(budget), Some(limit)) => in_use.push(BudgetUse {
                    budget: budget.clone(),
                    limit,
                    next_change: budget.data().next_change(month),
                    spending,
                }),
                _ if spending.totals.counted > 0 => without_budget.push(spending),
                _ => {}
            }
        }
        in_use.sort_by(|a, b| {
            let share = |one: &BudgetUse, other: &BudgetUse| {
                i128::from(one.spending.totals.counted) * i128::from(other.limit.cents())
            };
            share(b, a)
                .cmp(&share(a, b))
                .then_with(|| a.spending.name.cmp(&b.spending.name))
                .then_with(|| a.budget.id().cmp(&b.budget.id()))
        });
        without_budget.sort_by(|a, b| {
            let key = |spending: &CategorySpending| spending.totals.counted;
            key(b)
                .cmp(&key(a))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.category_id.cmp(&b.category_id))
        });
        Self {
            budgets: in_use,
            without_budget,
        }
    }

    pub fn limit(&self) -> i64 {
        self.budgets.iter().map(|line| line.limit.cents()).sum()
    }

    pub fn counted(&self) -> i64 {
        let lines = self.budgets.iter();
        lines.map(|line| line.spending.totals.counted).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::cents;

    fn month(year: i32, month: u8) -> Month {
        Month::new(year, month).unwrap()
    }

    fn data(amounts: &[(Month, Option<i64>)]) -> BudgetData {
        BudgetData {
            category_id: Uuid::nil(),
            external_reference: None,
            amounts: amounts
                .iter()
                .map(|(month, amount)| (*month, amount.map(cents)))
                .collect(),
        }
    }

    fn in_force(data: &BudgetData, first: Month, months: i32) -> Vec<Option<i64>> {
        (0..months)
            .map(|index| data.in_force(first.plus(index)).map(Amount::cents))
            .collect()
    }

    #[test]
    fn a_change_holds_from_its_month_and_leaves_the_previous_and_the_later_ones() {
        let started = data(&[(month(2025, 11), Some(10)), (month(2026, 2), Some(30))]);
        let changed = started.starting(month(2025, 12), cents(20));
        assert_eq!(
            in_force(&changed, month(2025, 10), 6),
            [None, Some(10), Some(20), Some(20), Some(30), Some(30)]
        );
        let repeated = changed.starting(month(2026, 1), cents(20));
        let next = |month| repeated.next_change(month);
        assert_eq!(next(month(2025, 11)), Some(month(2025, 12)));
        assert_eq!(next(month(2025, 12)), Some(month(2026, 1)));
        assert_eq!(next(month(2026, 2)), None);
    }

    #[test]
    fn ending_stops_the_chosen_month_and_every_later_one() {
        let two = data(&[(month(2025, 11), Some(10)), (month(2026, 2), Some(30))]);
        let ended = two.clone().ended(month(2025, 12));
        assert_eq!(
            in_force(&ended, month(2025, 11), 5),
            [Some(10), None, None, None, None]
        );
        assert_eq!(ended.next_change(month(2025, 11)), Some(month(2025, 12)));
        assert!(two.ended(month(2025, 11)).amounts.is_empty());
        let again = ended.starting(month(2026, 1), cents(5));
        assert_eq!(
            in_force(&again, month(2025, 11), 4),
            [Some(10), None, Some(5), Some(5)]
        );
    }

    fn spending(name: &str, counted: i64) -> CategorySpending {
        CategorySpending {
            category_id: Uuid::now_v7(),
            name: name.into(),
            is_category_removed: false,
            totals: Totals {
                counted,
                settled: 0,
            },
        }
    }

    #[test]
    fn the_status_compares_exact_amounts_and_the_worst_comes_first() {
        let now = month(2026, 1);
        let lines = [
            ("a", 7_999, 10_000, BudgetStatus::WithinLimit, 2_001),
            ("b", 8_000, 10_000, BudgetStatus::Attention, 2_000),
            ("c", 10_000, 10_000, BudgetStatus::Attention, 0),
            ("d", 10_001, 10_000, BudgetStatus::Exceeded, -1),
            ("e", 0, 10_000, BudgetStatus::WithinLimit, 10_000),
        ];
        let mut spent: Vec<_> = lines.iter().map(|line| spending(line.0, line.1)).collect();
        let budgets: Vec<Budget> = lines
            .iter()
            .zip(&spent)
            .map(|(line, spent)| {
                let data = BudgetData {
                    category_id: spent.category_id,
                    ..data(&[(now, Some(line.2))])
                };
                Budget::new(Uuid::nil(), Uuid::nil(), data).unwrap()
            })
            .collect();
        spent.extend([spending("f", 1), spending("g", 5), spending("h", 0)]);

        let shown = BudgetMonth::new(now, &budgets, spent.clone());
        let names: Vec<_> = shown
            .budgets
            .iter()
            .map(|line| line.spending.name.as_str())
            .collect();
        assert_eq!(names, ["d", "c", "b", "a", "e"]);
        for (name, _, _, status, remaining) in lines {
            let mut budgets = shown.budgets.iter();
            let line = budgets.find(|line| line.spending.name == name).unwrap();
            assert_eq!((line.status(), line.remaining()), (status, remaining));
        }
        assert_eq!([shown.counted(), shown.limit()], [36_000, 50_000]);
        let without: Vec<_> = shown
            .without_budget
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(without, ["g", "f"]);

        let before = BudgetMonth::new(now.plus(-1), &budgets, spent);
        assert!(before.budgets.is_empty());
        assert_eq!(before.without_budget.len(), 6);
    }
}
