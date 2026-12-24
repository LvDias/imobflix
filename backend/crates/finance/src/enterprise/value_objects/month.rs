use shared_kernel::UseCaseError;
use time::{Date, util};

use super::BillingDay;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Month {
    year: i32,
    month: time::Month,
}

impl Month {
    pub const YEARS: std::ops::RangeInclusive<i32> = 1900..=2199;

    pub fn new(year: i32, month: u8) -> Result<Self, UseCaseError> {
        if !Self::YEARS.contains(&year) {
            return Err(UseCaseError::validation("year", "Informe um ano válido."));
        }
        let month = time::Month::try_from(month)
            .map_err(|_| UseCaseError::validation("month", "Informe um mês de 1 a 12."))?;
        Ok(Self { year, month })
    }

    pub fn of(date: Date) -> Self {
        Self {
            year: date.year(),
            month: date.month(),
        }
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn number(self) -> u8 {
        self.month.into()
    }

    pub fn plus(self, months: i32) -> Self {
        let index = i32::from(self.number()) - 1 + months;
        let steps = u8::try_from(index.rem_euclid(12)).unwrap_or_default();
        Self {
            year: self.year + index.div_euclid(12),
            month: time::Month::January.nth_next(steps),
        }
    }

    pub fn months_until(self, later: Self) -> i32 {
        (later.year - self.year) * 12 + i32::from(later.number()) - i32::from(self.number())
    }

    pub fn first_day(self) -> Date {
        self.clamped(1)
    }

    pub fn last_day(self) -> Date {
        self.clamped(31)
    }

    pub fn on(self, day: BillingDay) -> Date {
        self.clamped(day.get())
    }

    pub fn same_day_as(self, original: Date) -> Date {
        self.clamped(original.day())
    }

    fn clamped(self, day: u8) -> Date {
        let day = day.min(util::days_in_month(self.month, self.year));
        Date::from_calendar_date(self.year, self.month, day).unwrap_or(Date::MAX)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_day_the_month_lacks_becomes_its_last_day_always_from_the_original() {
        let first = date!(2025 - 10 - 31);
        let dates: Vec<Date> = (0..6)
            .map(|index| Month::of(first).plus(index).same_day_as(first))
            .collect();
        assert_eq!(
            dates,
            [
                date!(2025 - 10 - 31),
                date!(2025 - 11 - 30),
                date!(2025 - 12 - 31),
                date!(2026 - 01 - 31),
                date!(2026 - 02 - 28),
                date!(2026 - 03 - 31),
            ]
        );
        let leap = Month::new(2028, 2).unwrap();
        assert_eq!(leap.same_day_as(first), date!(2028 - 02 - 29));
        assert_eq!(
            leap.on(BillingDay::new("due_day", 30).unwrap()),
            date!(2028 - 02 - 29)
        );
    }

    #[test]
    fn moves_across_years_in_both_directions() {
        let january = Month::new(2026, 1).unwrap();
        assert_eq!(january.plus(-1), Month::new(2025, 12).unwrap());
        assert_eq!(january.plus(-13), Month::new(2024, 12).unwrap());
        assert_eq!(january.plus(11), Month::new(2026, 12).unwrap());
        assert_eq!(january.plus(12), Month::new(2027, 1).unwrap());
        assert_eq!(january.first_day(), date!(2026 - 01 - 01));
        assert_eq!(january.last_day(), date!(2026 - 01 - 31));
        assert!(january < january.plus(1) && january.plus(-1) < january);
    }

    #[test]
    fn refuses_an_invalid_month_or_year_on_its_field() {
        for (year, month, field) in [
            (2026, 0, "month"),
            (2026, 13, "month"),
            (1899, 1, "year"),
            (2200, 1, "year"),
        ] {
            let error = Month::new(year, month).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some(field));
        }
    }
}
