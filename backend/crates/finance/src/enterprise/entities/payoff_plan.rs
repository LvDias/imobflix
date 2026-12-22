use std::cmp::Reverse;

use rust_decimal::Decimal;
use uuid::Uuid;

use super::CardDebt;
use crate::enterprise::value_objects::{Amount, interest_on};

const MAX_MONTHS: u16 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payoff {
    pub months: u16,
    pub interest: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saving {
    pub months: u16,
    pub interest: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayoffPlan {
    debts: Vec<(Uuid, Option<Payoff>)>,
}

struct OpenDebt {
    id: Uuid,
    fraction: Decimal,
    payment: i64,
    balance: i64,
    interest: i64,
    settled_in: Option<u16>,
    is_beyond_the_limit: bool,
}

impl OpenDebt {
    fn new(debt: &CardDebt) -> Self {
        let data = debt.data();
        Self {
            id: debt.id(),
            fraction: data.monthly_rate.fraction(),
            payment: data.monthly_payment.cents(),
            balance: data.balance.cents(),
            interest: 0,
            settled_in: None,
            is_beyond_the_limit: false,
        }
    }

    fn is_moving(&self) -> bool {
        self.balance > 0 && !self.is_beyond_the_limit
    }

    fn add_interest(&mut self) {
        if self.is_moving() {
            let interest = interest_on(self.balance, self.fraction);
            self.balance += interest;
            self.interest += interest;
        }
    }

    fn receive(&mut self, offered: i64) -> i64 {
        if self.is_beyond_the_limit {
            return offered;
        }
        let paid = offered.min(self.balance);
        self.balance -= paid;
        paid
    }

    fn close_month(&mut self, month: u16) {
        if self.balance == 0 {
            self.settled_in.get_or_insert(month);
        } else if self.balance > Amount::MAX_CENTS {
            self.is_beyond_the_limit = true;
        }
    }
}

pub fn sort_by_payoff_order(debts: &mut [CardDebt]) {
    debts.sort_by_key(|debt| {
        let data = debt.data();
        (Reverse(data.monthly_rate), data.balance, debt.id())
    });
}

impl PayoffPlan {
    pub fn new(debts: &[CardDebt], extra: i64) -> Self {
        let mut ordered = debts.to_vec();
        sort_by_payoff_order(&mut ordered);
        let mut open: Vec<OpenDebt> = ordered.iter().map(OpenDebt::new).collect();
        for month in 1..=MAX_MONTHS {
            if !open.iter().any(OpenDebt::is_moving) {
                break;
            }
            let mut left = extra;
            for debt in &mut open {
                debt.add_interest();
                left += debt.payment - debt.receive(debt.payment);
            }
            for debt in &mut open {
                if !debt.is_beyond_the_limit {
                    left -= debt.receive(left);
                }
                debt.close_month(month);
            }
        }
        Self {
            debts: open
                .into_iter()
                .map(|debt| {
                    let payoff = debt.settled_in.map(|months| Payoff {
                        months,
                        interest: debt.interest,
                    });
                    (debt.id, payoff)
                })
                .collect(),
        }
    }

    pub fn debts(&self) -> &[(Uuid, Option<Payoff>)] {
        &self.debts
    }

    pub fn total(&self) -> Option<Payoff> {
        let none = Payoff {
            months: 0,
            interest: 0,
        };
        self.debts.iter().try_fold(none, |total, (_, payoff)| {
            payoff.map(|payoff| Payoff {
                months: total.months.max(payoff.months),
                interest: total.interest + payoff.interest,
            })
        })
    }

    pub fn saving_over(&self, without_extra: &Self) -> Option<Saving> {
        let (with, without) = (self.total()?, without_extra.total()?);
        Some(Saving {
            months: without.months.saturating_sub(with.months),
            interest: without.interest - with.interest,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::CardDebtData;
    use crate::enterprise::value_objects::MonthlyRate;
    use crate::test_support::{card_debt_data, cents};

    fn debt(balance: i64, rate: &str, payment: i64) -> CardDebt {
        let data = CardDebtData {
            balance: cents(balance),
            monthly_rate: MonthlyRate::parse("monthly_rate", rate).unwrap(),
            monthly_payment: cents(payment),
            ..card_debt_data()
        };
        CardDebt::new(Uuid::now_v7(), Uuid::now_v7(), data).unwrap()
    }

    fn payoff(months: u16, interest: i64) -> Option<Payoff> {
        Some(Payoff { months, interest })
    }

    #[test]
    fn the_highest_rate_comes_first_then_the_lowest_balance_then_the_oldest() {
        let [a, b, c, d] = [
            debt(320_000, "12.5", 60_000),
            debt(180_000, "9.9", 30_000),
            debt(95_000, "12.50", 20_000),
            debt(95_000, "12.5", 20_000),
        ];
        let mut debts = vec![d.clone(), a.clone(), b.clone(), c.clone()];
        sort_by_payoff_order(&mut debts);
        assert!(c.id() < d.id());
        assert_eq!(debts, [c, d, a, b]);
    }

    #[test]
    fn a_debt_that_never_ends_has_no_term_and_an_extra_can_end_it() {
        let debts = [debt(100_000, "15", 15_000)];
        let without = PayoffPlan::new(&debts, 0);
        assert_eq!(without.total(), None);
        assert_eq!(without.debts(), [(debts[0].id(), None)]);
        let with = PayoffPlan::new(&debts, 5_000);
        assert_eq!(with.total(), payoff(10, 98_483));
        assert_eq!(with.saving_over(&without), None);
    }

    #[test]
    fn a_balance_beyond_the_limit_ends_nothing_but_the_others_still_end() {
        let runaway = debt(Amount::MAX_CENTS, "100", 1);
        let calm = debt(1_000, "0", 100);
        let plan = PayoffPlan::new(&[runaway.clone(), calm.clone()], 0);
        assert_eq!(
            plan.debts(),
            [(runaway.id(), None), (calm.id(), payoff(10, 0))]
        );
        assert_eq!(plan.total(), None);
        let with_extra = PayoffPlan::new(&[runaway.clone(), calm.clone()], 100);
        assert_eq!(
            with_extra.debts(),
            [(runaway.id(), None), (calm.id(), payoff(6, 0))]
        );
    }

    #[test]
    fn a_plan_takes_600_months_at_most() {
        let months = |balance| PayoffPlan::new(&[debt(balance, "0", 1)], 0).total();
        assert_eq!(months(600), payoff(600, 0));
        assert_eq!(months(601), None);
    }

    #[test]
    fn what_a_debt_does_not_use_goes_on_to_the_next_in_the_same_month() {
        let small = debt(100, "2", 1_000);
        let large = debt(5_000, "0", 100);
        let plan = PayoffPlan::new(&[large.clone(), small.clone()], 0);
        assert_eq!(
            plan.debts(),
            [(small.id(), payoff(1, 2)), (large.id(), payoff(5, 0))]
        );
    }

    #[test]
    fn without_debts_or_extra_there_is_nothing_to_save() {
        let empty = PayoffPlan::new(&[], 30_000);
        assert_eq!(empty.total(), payoff(0, 0));
        let debts = [debt(320_000, "12.5", 60_000), debt(180_000, "9.9", 30_000)];
        let plan = PayoffPlan::new(&debts, 0);
        let nothing = Saving {
            months: 0,
            interest: 0,
        };
        assert_eq!(plan.saving_over(&plan), Some(nothing));
    }
}
