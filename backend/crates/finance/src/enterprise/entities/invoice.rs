use time::Date;
use uuid::Uuid;

use crate::enterprise::value_objects::{BillingDay, EntryStatus, Month};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceStatus {
    Open,
    Closed,
    Late,
    Paid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoicePayment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub book_id: Uuid,
    pub card_id: Uuid,
    pub closing_on: Date,
    pub paid_on: Date,
    pub account_id: Uuid,
    pub total: i64,
    pub entry_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillingDays {
    pub closing: BillingDay,
    pub due: BillingDay,
}

impl BillingDays {
    fn first_closing_from(self, day: Date) -> Date {
        let month = Month::of(day);
        let closing = month.on(self.closing);
        if closing < day {
            month.plus(1).on(self.closing)
        } else {
            closing
        }
    }

    fn last_closing_until(self, day: Date) -> Date {
        let month = Month::of(day);
        let closing = month.on(self.closing);
        if closing > day {
            month.plus(-1).on(self.closing)
        } else {
            closing
        }
    }

    fn due_after(self, closing: Date) -> Date {
        let month = Month::of(closing);
        let due = month.on(self.due);
        if due > closing {
            due
        } else {
            month.plus(1).on(self.due)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviousBillingDays {
    pub valid_until: Date,
    pub days: BillingDays,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvoicePeriod {
    pub first_day: Date,
    pub closing_on: Date,
    pub due_on: Date,
}

impl InvoicePeriod {
    pub fn month(&self) -> Month {
        Month::of(self.due_on)
    }

    pub fn is_open(&self, today: Date) -> bool {
        today <= self.closing_on
    }

    pub fn nearest_day_to(&self, day: Date) -> Date {
        day.clamp(self.first_day, self.closing_on)
    }

    pub fn status(&self, totals: &InvoiceTotals, today: Date) -> Option<InvoiceStatus> {
        if self.is_open(today) {
            Some(InvoiceStatus::Open)
        } else if totals.pending_count > 0 && self.due_on < today {
            Some(InvoiceStatus::Late)
        } else if totals.pending_count > 0 {
            Some(InvoiceStatus::Closed)
        } else {
            (totals.settled_count > 0).then_some(InvoiceStatus::Paid)
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InvoiceTotals {
    pub pending: i64,
    pub pending_count: i64,
    pub settled: i64,
    pub settled_count: i64,
}

impl InvoiceTotals {
    pub fn of(status: EntryStatus, cents: i64, count: i64) -> Self {
        match status {
            EntryStatus::Pending => Self {
                pending: cents,
                pending_count: count,
                ..Self::default()
            },
            EntryStatus::Settled => Self {
                settled: cents,
                settled_count: count,
                ..Self::default()
            },
            EntryStatus::Cancelled => Self::default(),
        }
    }

    pub fn plus(self, other: Self) -> Self {
        Self {
            pending: self.pending + other.pending,
            pending_count: self.pending_count + other.pending_count,
            settled: self.settled + other.settled,
            settled_count: self.settled_count + other.settled_count,
        }
    }
}

pub struct BillingCalendar {
    previous: Vec<PreviousBillingDays>,
    current: BillingDays,
}

impl BillingCalendar {
    pub fn new(
        current: BillingDays,
        previous: impl IntoIterator<Item = PreviousBillingDays>,
    ) -> Self {
        let mut previous: Vec<_> = previous.into_iter().collect();
        previous.sort_by_key(|old| old.valid_until);
        Self { previous, current }
    }

    pub fn invoice_of(&self, day: Date) -> InvoicePeriod {
        let (closing_on, days) = self.closing_from(day);
        InvoicePeriod {
            first_day: day_after(self.closing_until(day_before(closing_on))),
            closing_on,
            due_on: days.due_after(closing_on),
        }
    }

    pub fn closing_on(&self, day: Date) -> Option<InvoicePeriod> {
        if !Month::YEARS.contains(&day.year()) {
            return None;
        }
        Some(self.invoice_of(day)).filter(|period| period.closing_on == day)
    }

    pub fn before(&self, period: &InvoicePeriod) -> InvoicePeriod {
        self.invoice_of(day_before(period.first_day))
    }

    pub fn after(&self, period: &InvoicePeriod) -> InvoicePeriod {
        self.invoice_of(day_after(period.closing_on))
    }

    pub fn installment_days(&self, dates: impl IntoIterator<Item = Date>) -> Vec<Date> {
        let mut dates = dates.into_iter().peekable();
        let mut invoice = dates.peek().map(|first| self.invoice_of(*first));
        dates
            .map_while(|date| {
                let current = invoice?;
                invoice = Some(self.after(&current));
                Some(current.nearest_day_to(date))
            })
            .collect()
    }

    fn closing_from(&self, day: Date) -> (Date, BillingDays) {
        let mut from = day;
        for old in &self.previous {
            let closing = old.days.first_closing_from(from);
            if closing <= old.valid_until {
                return (closing, old.days);
            }
            from = from.max(day_after(old.valid_until));
        }
        (self.current.first_closing_from(from), self.current)
    }

    fn closing_until(&self, day: Date) -> Date {
        let (mut until, mut days) = (day, self.current);
        for old in self.previous.iter().rev() {
            let closing = days.last_closing_until(until);
            if closing > old.valid_until {
                return closing;
            }
            until = until.min(old.valid_until);
            days = old.days;
        }
        days.last_closing_until(until)
    }
}

fn day_after(day: Date) -> Date {
    day.next_day().unwrap_or(day)
}

fn day_before(day: Date) -> Date {
    day.previous_day().unwrap_or(day)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn days(closing: i64, due: i64) -> BillingDays {
        BillingDays {
            closing: BillingDay::new("closing_day", closing).unwrap(),
            due: BillingDay::new("due_day", due).unwrap(),
        }
    }

    fn until(valid_until: Date, closing: i64, due: i64) -> PreviousBillingDays {
        PreviousBillingDays {
            valid_until,
            days: days(closing, due),
        }
    }

    #[test]
    fn the_closing_day_belongs_to_the_invoice_that_closes_and_the_next_day_does_not() {
        for (closing, due, bought, closes, due_on) in [
            (
                25,
                5,
                date!(2025 - 11 - 25),
                date!(2025 - 11 - 25),
                date!(2025 - 12 - 05),
            ),
            (
                25,
                5,
                date!(2025 - 11 - 26),
                date!(2025 - 12 - 25),
                date!(2026 - 01 - 05),
            ),
            (
                5,
                12,
                date!(2026 - 01 - 05),
                date!(2026 - 01 - 05),
                date!(2026 - 01 - 12),
            ),
            (
                5,
                5,
                date!(2026 - 01 - 05),
                date!(2026 - 01 - 05),
                date!(2026 - 02 - 05),
            ),
            (
                31,
                10,
                date!(2025 - 11 - 30),
                date!(2025 - 11 - 30),
                date!(2025 - 12 - 10),
            ),
            (
                31,
                10,
                date!(2025 - 12 - 01),
                date!(2025 - 12 - 31),
                date!(2026 - 01 - 10),
            ),
            (
                31,
                10,
                date!(2026 - 02 - 28),
                date!(2026 - 02 - 28),
                date!(2026 - 03 - 10),
            ),
            (
                31,
                10,
                date!(2028 - 02 - 29),
                date!(2028 - 02 - 29),
                date!(2028 - 03 - 10),
            ),
            (
                30,
                31,
                date!(2026 - 02 - 28),
                date!(2026 - 02 - 28),
                date!(2026 - 03 - 31),
            ),
        ] {
            let period = BillingCalendar::new(days(closing, due), []).invoice_of(bought);
            assert_eq!(
                (period.closing_on, period.due_on),
                (closes, due_on),
                "{bought}"
            );
            assert!((period.first_day..=period.closing_on).contains(&bought));
            assert_eq!(period.month(), Month::of(due_on));
        }
    }

    #[test]
    fn invoices_follow_each_other_without_a_gap_or_a_day_in_two_of_them() {
        for previous in [
            vec![],
            vec![until(date!(2026 - 01 - 14), 25, 5)],
            vec![until(date!(2026 - 01 - 14), 5, 12)],
            vec![
                until(date!(2026 - 03 - 31), 31, 10),
                until(date!(2026 - 01 - 14), 25, 5),
                until(date!(2026 - 01 - 15), 3, 9),
            ],
        ] {
            let calendar = BillingCalendar::new(days(15, 20), previous);
            let mut period = calendar.invoice_of(date!(2025 - 06 - 01));
            let mut day = period.first_day;
            while day < date!(2027 - 01 - 01) {
                if day > period.closing_on {
                    let next = calendar.after(&period);
                    assert_eq!(calendar.before(&next), period);
                    assert_eq!(calendar.closing_on(next.closing_on), Some(next));
                    period = next;
                }
                assert_eq!(calendar.invoice_of(day), period, "{day}");
                assert!(period.due_on > period.closing_on);
                day = day.next_day().unwrap();
            }
        }
    }

    #[test]
    fn each_installment_has_its_own_invoice_and_none_is_skipped() {
        let changed = until(date!(2027 - 02 - 14), 5, 12);
        for closing in 1..=31 {
            for previous in [vec![], vec![changed]] {
                let calendar = BillingCalendar::new(days(closing, 10), previous);
                let mut bought = date!(2027 - 01 - 01);
                while bought < date!(2028 - 03 - 01) {
                    let dates =
                        (0..12).map(|part| Month::of(bought).plus(part).same_day_as(bought));
                    let mut invoice = calendar.invoice_of(bought);
                    let billed = calendar.installment_days(dates);
                    assert_eq!(billed.len(), 12);
                    assert_eq!(billed[0], bought);
                    for day in billed {
                        assert_eq!(calendar.invoice_of(day), invoice, "{closing} {bought}");
                        invoice = calendar.after(&invoice);
                    }
                    bought = bought.next_day().unwrap();
                }
            }
        }
    }

    #[test]
    fn new_days_leave_the_closed_invoices_as_they_were() {
        let before = BillingCalendar::new(days(25, 5), []);
        for (closing, due) in [(5, 12), (28, 5), (14, 15), (25, 20)] {
            let changed = until(date!(2026 - 01 - 14), 25, 5);
            let after = BillingCalendar::new(days(closing, due), [changed]);
            let mut day = date!(2025 - 06 - 01);
            while day <= date!(2025 - 12 - 25) {
                assert_eq!(after.invoice_of(day), before.invoice_of(day), "{day}");
                day = day.next_day().unwrap();
            }
            let open = after.invoice_of(date!(2025 - 12 - 26));
            assert_eq!(open.first_day, date!(2025 - 12 - 26));
            assert!(open.closing_on > changed.valid_until);
        }
    }

    #[test]
    fn a_date_that_is_not_a_closing_is_no_invoice() {
        let calendar = BillingCalendar::new(days(25, 5), []);
        for day in [
            date!(2026 - 01 - 24),
            Date::MIN,
            Date::MAX,
            date!(1899 - 12 - 25),
        ] {
            assert_eq!(calendar.closing_on(day), None);
        }
    }

    #[test]
    fn the_state_comes_from_the_dates_and_from_what_is_pending() {
        let period = BillingCalendar::new(days(25, 5), []).invoice_of(date!(2025 - 12 - 10));
        let pending = InvoiceTotals {
            pending: 100,
            pending_count: 1,
            settled: 200,
            settled_count: 1,
        };
        let paid = InvoiceTotals {
            settled: 200,
            settled_count: 1,
            ..InvoiceTotals::default()
        };
        for (totals, today, expected) in [
            (pending, date!(2025 - 12 - 25), Some(InvoiceStatus::Open)),
            (pending, date!(2025 - 12 - 26), Some(InvoiceStatus::Closed)),
            (pending, date!(2026 - 01 - 05), Some(InvoiceStatus::Closed)),
            (pending, date!(2026 - 01 - 06), Some(InvoiceStatus::Late)),
            (paid, date!(2025 - 12 - 26), Some(InvoiceStatus::Paid)),
            (paid, date!(2026 - 01 - 06), Some(InvoiceStatus::Paid)),
            (
                InvoiceTotals::default(),
                date!(2025 - 12 - 25),
                Some(InvoiceStatus::Open),
            ),
            (InvoiceTotals::default(), date!(2026 - 01 - 06), None),
        ] {
            assert_eq!(period.status(&totals, today), expected, "{today}");
        }
    }
}
