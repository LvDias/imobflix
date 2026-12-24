use shared_kernel::UseCaseError;
use time::Date;

use super::{BillingDay, Frequency, Month};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeSchedule {
    due_month: Option<time::Month>,
    due_day: BillingDay,
    notice_day: BillingDay,
}

impl ChargeSchedule {
    pub fn new(
        frequency: Frequency,
        due_month: Option<u8>,
        due_day: BillingDay,
        notice_day: BillingDay,
    ) -> Result<Self, UseCaseError> {
        let refused = |field, message| Err(UseCaseError::validation(field, message));
        let due_month = match (frequency, due_month) {
            (Frequency::Monthly, None) => None,
            (Frequency::Yearly, Some(month)) => match time::Month::try_from(month) {
                Ok(month) => Some(month),
                Err(_) => return refused("month", "Informe um mês de 1 a 12."),
            },
            (Frequency::Yearly, None) => return refused("month", "Escolha o mês."),
            (Frequency::Monthly, Some(_)) => {
                return refused("month", "Só uma cobrança anual tem mês.");
            }
            (Frequency::Once, _) => return refused("frequency", "Escolha mensal ou anual."),
        };
        Ok(Self {
            due_month,
            due_day,
            notice_day,
        })
    }

    pub fn frequency(self) -> Frequency {
        match self.due_month {
            None => Frequency::Monthly,
            Some(_) => Frequency::Yearly,
        }
    }

    pub fn due_month(self) -> Option<u8> {
        self.due_month.map(u8::from)
    }

    pub fn due_day(self) -> BillingDay {
        self.due_day
    }

    pub fn notice_day(self) -> BillingDay {
        self.notice_day
    }

    pub fn first_due_from(self, date: Date) -> Date {
        let (first, step) = match self.due_month {
            None => (Month::of(date), 1),
            Some(month) => {
                let months = i32::from(u8::from(month)) - i32::from(u8::from(date.month()));
                (Month::of(date).plus(months), 12)
            }
        };
        let due = first.on(self.due_day);
        if due >= date {
            due
        } else {
            first.plus(step).on(self.due_day)
        }
    }

    pub fn first_due_after(self, date: Date) -> Date {
        self.first_due_from(date.saturating_add(time::Duration::DAY))
    }

    pub fn due_dates_between(self, first_due: Date, until: Date) -> u32 {
        if first_due >= until {
            return 0;
        }
        let step = if self.due_month.is_none() { 1 } else { 12 };
        let first = Month::of(first_due);
        let cycles = first.months_until(Month::of(until)) / step;
        let last_due = first.plus(cycles * step).on(self.due_day);
        u32::try_from(cycles + i32::from(last_due < until)).unwrap_or_default()
    }

    pub fn notice_for(self, due_date: Date) -> Date {
        let month = Month::of(due_date);
        if self.notice_day > self.due_day {
            month.plus(-1).on(self.notice_day)
        } else {
            month.on(self.notice_day)
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn schedule(due_month: Option<u8>, due_day: i64, notice_day: i64) -> ChargeSchedule {
        let frequency = match due_month {
            None => Frequency::Monthly,
            Some(_) => Frequency::Yearly,
        };
        ChargeSchedule::new(
            frequency,
            due_month,
            BillingDay::new("due_day", due_day).unwrap(),
            BillingDay::new("notice_day", notice_day).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn the_next_due_date_is_the_first_after_paid_until_from_the_original_day() {
        let last_day = schedule(None, 31, 25);
        let dates: Vec<Date> = std::iter::successors(Some(date!(2025 - 12 - 31)), |date| {
            Some(last_day.first_due_after(*date))
        })
        .take(5)
        .collect();
        assert_eq!(
            dates,
            [
                date!(2025 - 12 - 31),
                date!(2026 - 01 - 31),
                date!(2026 - 02 - 28),
                date!(2026 - 03 - 31),
                date!(2026 - 04 - 30),
            ]
        );
        let tenth = schedule(None, 10, 5);
        for (paid_until, next) in [
            (date!(2025 - 11 - 09), date!(2025 - 11 - 10)),
            (date!(2025 - 11 - 10), date!(2025 - 12 - 10)),
            (date!(2025 - 12 - 31), date!(2026 - 01 - 10)),
        ] {
            assert_eq!(tenth.first_due_after(paid_until), next);
        }
        assert_eq!(
            tenth.first_due_from(date!(2025 - 11 - 10)),
            date!(2025 - 11 - 10)
        );
    }

    #[test]
    fn a_yearly_charge_is_due_once_a_year_also_in_a_leap_year() {
        let february = schedule(Some(2), 29, 1);
        for (paid_until, next) in [
            (date!(2027 - 02 - 27), date!(2027 - 02 - 28)),
            (date!(2027 - 02 - 28), date!(2028 - 02 - 29)),
            (date!(2027 - 12 - 31), date!(2028 - 02 - 29)),
        ] {
            assert_eq!(february.first_due_after(paid_until), next);
        }
    }

    #[test]
    fn due_dates_are_counted_as_if_visited_one_by_one() {
        let start = date!(2027 - 11 - 29);
        for schedule in [
            schedule(None, 1, 1),
            schedule(None, 31, 25),
            schedule(Some(2), 29, 1),
            schedule(Some(12), 31, 1),
        ] {
            let first = schedule.first_due_from(start);
            for days in 0..1_600 {
                let until = start + time::Duration::days(days);
                let visited = std::iter::successors(Some(first), |date| {
                    Some(schedule.first_due_after(*date))
                })
                .take_while(|date| *date < until)
                .count();
                let counted = schedule.due_dates_between(first, until);
                assert_eq!(usize::try_from(counted).unwrap(), visited, "{until}");
            }
        }
        let monthly = schedule(None, 10, 5);
        let (first, until) = (date!(1900 - 01 - 10), date!(2026 - 01 - 10));
        assert_eq!(monthly.due_dates_between(first, until), 126 * 12);
    }

    #[test]
    fn a_notice_day_after_the_due_day_falls_in_the_month_before() {
        for (due_month, due_day, notice_day, due_date, notice) in [
            (None, 10, 5, date!(2026 - 01 - 10), date!(2026 - 01 - 05)),
            (None, 10, 10, date!(2026 - 01 - 10), date!(2026 - 01 - 10)),
            (None, 3, 28, date!(2026 - 01 - 03), date!(2025 - 12 - 28)),
            (None, 5, 31, date!(2026 - 03 - 05), date!(2026 - 02 - 28)),
            (None, 31, 30, date!(2026 - 02 - 28), date!(2026 - 02 - 28)),
            (Some(1), 3, 20, date!(2026 - 01 - 03), date!(2025 - 12 - 20)),
        ] {
            let schedule = schedule(due_month, due_day, notice_day);
            assert_eq!(schedule.notice_for(due_date), notice);
        }
    }

    #[test]
    fn only_a_yearly_charge_has_a_month_and_it_always_does() {
        let day = BillingDay::new("due_day", 1).unwrap();
        for (frequency, month, field) in [
            (Frequency::Yearly, None, "month"),
            (Frequency::Yearly, Some(0), "month"),
            (Frequency::Yearly, Some(13), "month"),
            (Frequency::Monthly, Some(1), "month"),
            (Frequency::Once, None, "frequency"),
        ] {
            let refused = ChargeSchedule::new(frequency, month, day, day);
            let error = refused.unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some(field));
        }
    }
}
