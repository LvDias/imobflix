use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::Date;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{MissingTarget, Month, cut_percentage};

pub type ReserveGoal = BookRecord<ReserveGoalData>;

#[derive(Clone, PartialEq, Eq)]
pub struct ReserveGoalData {
    pub months: i32,
}

impl ReserveGoalData {
    pub const STARTING_MONTHS: i32 = 6;
}

impl BookRecordData for ReserveGoalData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if !(1..=60).contains(&self.months) {
            return Err(UseCaseError::validation(
                "months",
                "Informe de 1 a 60 meses.",
            ));
        }
        Ok(self)
    }
}

#[derive(Clone, Copy)]
pub struct ReserveWindow {
    pub today: Date,
}

impl ReserveWindow {
    const MONTHS: i32 = 12;

    pub fn first_day(self) -> Date {
        Month::of(self.today).plus(-Self::MONTHS).first_day()
    }

    pub fn last_day(self) -> Date {
        Month::of(self.today).plus(-1).last_day()
    }

    fn complete_months_since(self, first_expense: Date) -> i64 {
        let current = Month::of(self.today);
        (1..=Self::MONTHS)
            .filter(|back| current.plus(-back) >= Month::of(first_expense))
            .max()
            .map_or(0, i64::from)
    }
}

#[derive(Clone, Copy, Default)]
pub struct ReserveMovements {
    pub invested: i64,
    pub redeemed: i64,
    pub expenses_in_window: i64,
    pub first_expense: Option<Date>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ReserveTarget {
    pub amount: i64,
    pub missing: i64,
    pub percentage: Decimal,
    pub average_expense: i64,
    pub complete_months: i64,
    pub covered_months: Decimal,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Reserve {
    pub months: i32,
    pub version: Option<i32>,
    pub saved: i64,
    pub target: Result<ReserveTarget, MissingTarget>,
}

impl Reserve {
    pub fn new(
        goal: Option<&ReserveGoal>,
        movements: ReserveMovements,
        window: ReserveWindow,
    ) -> Self {
        let months = goal.map_or(ReserveGoalData::STARTING_MONTHS, |goal| goal.data().months);
        let saved = (movements.invested - movements.redeemed).max(0);
        let complete_months = movements
            .first_expense
            .map_or(0, |date| window.complete_months_since(date));
        Self {
            months,
            version: goal.map(ReserveGoal::version),
            saved,
            target: target(months, saved, movements.expenses_in_window, complete_months),
        }
    }
}

fn target(
    months: i32,
    saved: i64,
    expenses: i64,
    complete_months: i64,
) -> Result<ReserveTarget, MissingTarget> {
    if complete_months == 0 {
        return Err(MissingTarget::NoCompleteMonth);
    }
    if expenses == 0 {
        return Err(MissingTarget::NoRecentExpense);
    }
    let parts = i128::from(complete_months);
    let total = i128::from(expenses);
    let cents = |value: i128| i64::try_from(value).unwrap_or(i64::MAX);
    let amount = cents((i128::from(months) * total + parts - 1) / parts);
    let half_months = i128::from(saved) * parts * 2 / total;
    Ok(ReserveTarget {
        amount,
        missing: (amount - saved).max(0),
        percentage: cut_percentage(saved, amount),
        average_expense: cents((total * 2 + parts) / (parts * 2)),
        complete_months,
        covered_months: Decimal::from_i128_with_scale(half_months * 5, 1),
    })
}

#[cfg(test)]
mod tests {
    use time::macros::date;
    use uuid::Uuid;

    use super::*;

    const WINDOW: ReserveWindow = ReserveWindow {
        today: date!(2026 - 01 - 15),
    };

    fn reserve(saved: i64, expenses: i64, first_expense: Option<Date>) -> Reserve {
        let movements = ReserveMovements {
            invested: saved,
            redeemed: 0,
            expenses_in_window: expenses,
            first_expense,
        };
        Reserve::new(None, movements, WINDOW)
    }

    #[test]
    fn the_window_is_the_last_12_complete_months() {
        assert_eq!(WINDOW.first_day(), date!(2025 - 01 - 01));
        assert_eq!(WINDOW.last_day(), date!(2025 - 12 - 31));
        for (first, expected) in [
            (date!(2020 - 05 - 09), 12),
            (date!(2025 - 01 - 31), 12),
            (date!(2025 - 02 - 01), 11),
            (date!(2025 - 12 - 31), 1),
            (date!(2026 - 01 - 01), 0),
            (date!(2026 - 03 - 01), 0),
        ] {
            assert_eq!(WINDOW.complete_months_since(first), expected, "{first}");
        }
    }

    #[test]
    fn the_goal_comes_from_the_total_and_not_from_the_rounded_average() {
        let target = reserve(300_000, 8_496_449, Some(date!(2025 - 01 - 02)))
            .target
            .unwrap();
        assert_eq!(target.amount, 4_248_225);
        assert_eq!(target.average_expense, 708_037);
        assert_eq!(target.percentage.to_string(), "7.0");
        assert_eq!(target.missing, 3_948_225);
        assert_eq!(target.covered_months.to_string(), "0.0");
    }

    #[test]
    fn saving_the_whole_goal_covers_all_its_months() {
        let data = ReserveGoalData { months: 3 };
        let goal = ReserveGoal::new(Uuid::nil(), Uuid::nil(), data).unwrap();
        let target = |invested| {
            let movements = ReserveMovements {
                invested,
                redeemed: 0,
                expenses_in_window: 6_000_001,
                first_expense: Some(date!(2024 - 01 - 01)),
            };
            Reserve::new(Some(&goal), movements, WINDOW).target.unwrap()
        };
        let amount = target(0).amount;
        assert_eq!(amount, 1_500_001);
        let reached = target(amount);
        assert_eq!(reached.missing, 0);
        assert_eq!(reached.covered_months.to_string(), "3.0");
    }

    #[test]
    fn a_newer_book_divides_by_its_own_months_and_says_how_long_the_money_lasts() {
        for (saved, covered, missing) in [
            (349_999, "3.0", 250_001),
            (350_000, "3.5", 250_000),
            (600_000, "6.0", 0),
            (700_000, "7.0", 0),
        ] {
            let target = reserve(saved, 200_000, Some(date!(2025 - 11 - 20)))
                .target
                .unwrap();
            assert_eq!((target.complete_months, target.amount), (2, 600_000));
            assert_eq!(target.covered_months.to_string(), covered);
            assert_eq!(target.missing, missing);
        }
    }

    #[test]
    fn without_a_complete_month_of_expenses_there_is_an_amount_saved_and_no_goal() {
        for (first, reason) in [
            (None, MissingTarget::NoCompleteMonth),
            (Some(date!(2026 - 01 - 02)), MissingTarget::NoCompleteMonth),
            (Some(date!(2024 - 01 - 02)), MissingTarget::NoRecentExpense),
        ] {
            let reserve = reserve(500, 0, first);
            assert_eq!((reserve.saved, reserve.months), (500, 6));
            assert_eq!(reserve.target, Err(reason));
        }
    }

    #[test]
    fn redeeming_more_than_was_invested_leaves_zero() {
        let movements = ReserveMovements {
            invested: 100,
            redeemed: 101,
            ..ReserveMovements::default()
        };
        assert_eq!(Reserve::new(None, movements, WINDOW).saved, 0);
    }

    #[test]
    fn accepts_1_to_60_months() {
        for (months, accepted) in [(-1, false), (0, false), (1, true), (60, true), (61, false)] {
            let data = ReserveGoalData { months };
            let field = ReserveGoal::new(Uuid::nil(), Uuid::nil(), data)
                .err()
                .and_then(|error| error.body().error.field);
            assert_eq!(field.is_none(), accepted, "{months}");
        }
    }
}
