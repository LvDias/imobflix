use time::{Date, Month, util};

/// Both days count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: Date,
    pub to: Date,
}

impl Span {
    /// Whole months, counted since the year zero.
    fn of_months(first: i32, last: i32) -> Self {
        let day = |index: i32, is_last: bool| {
            let year = index.div_euclid(12);
            let steps = u8::try_from(index.rem_euclid(12)).unwrap_or_default();
            let month = Month::January.nth_next(steps);
            let day = if is_last {
                util::days_in_month(month, year)
            } else {
                1
            };
            // Never out of range: the years go from 2000 to 2100, or are the one of today.
            Date::from_calendar_date(year, month, day).unwrap_or(Date::MAX)
        };
        Self {
            from: day(first, false),
            to: day(last, true),
        }
    }
}

/// Kept as it was chosen, never as dates: in January the card moves on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    ThisMonth,
    LastMonth,
    ThisYear,
    Last12Months,
    Month { year: u16, month: u8 },
}

impl Period {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "this_month" => Self::ThisMonth,
            "last_month" => Self::LastMonth,
            "this_year" => Self::ThisYear,
            "last_12_months" => Self::Last12Months,
            _ => {
                let (year, month) = text.split_once('-')?;
                let is_written_as_a_month = year.len() == 4
                    && month.len() == 2
                    && [year, month]
                        .concat()
                        .bytes()
                        .all(|byte| byte.is_ascii_digit());
                if !is_written_as_a_month {
                    return None;
                }
                let (year, month) = (year.parse().ok()?, month.parse().ok()?);
                if !(2000..=2100).contains(&year) || !(1..=12).contains(&month) {
                    return None;
                }
                Self::Month { year, month }
            }
        })
    }

    pub fn is_one_month(self) -> bool {
        matches!(self, Self::ThisMonth | Self::LastMonth | Self::Month { .. })
    }

    /// `today` is the day in São Paulo.
    pub fn span(self, today: Date) -> Span {
        let (first, last) = self.months(today);
        Span::of_months(first, last)
    }

    /// Only of a period of one month.
    pub fn month_before(self, today: Date) -> Option<Span> {
        let (month, _) = self.months(today);
        self.is_one_month()
            .then(|| Span::of_months(month - 1, month - 1))
    }

    fn months(self, today: Date) -> (i32, i32) {
        let index = |year: i32, month: u8| year * 12 + i32::from(month) - 1;
        let now = index(today.year(), today.month().into());
        match self {
            Self::ThisMonth => (now, now),
            Self::LastMonth => (now - 1, now - 1),
            Self::ThisYear => (index(today.year(), 1), index(today.year(), 12)),
            Self::Last12Months => (now - 11, now),
            Self::Month { year, month } => {
                let month = index(year.into(), month);
                (month, month)
            }
        }
    }
}

impl std::fmt::Display for Period {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ThisMonth => f.write_str("this_month"),
            Self::LastMonth => f.write_str("last_month"),
            Self::ThisYear => f.write_str("this_year"),
            Self::Last12Months => f.write_str("last_12_months"),
            Self::Month { year, month } => write!(f, "{year:04}-{month:02}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn the_dates_of_a_choice_move_with_the_day() {
        let january = date!(2027 - 01 - 31);
        for (text, from, to, before) in [
            (
                "this_month",
                date!(2027 - 01 - 01),
                date!(2027 - 01 - 31),
                Some(date!(2026 - 12 - 31)),
            ),
            (
                "last_month",
                date!(2026 - 12 - 01),
                date!(2026 - 12 - 31),
                Some(date!(2026 - 11 - 30)),
            ),
            (
                "this_year",
                date!(2027 - 01 - 01),
                date!(2027 - 12 - 31),
                None,
            ),
            (
                "last_12_months",
                date!(2026 - 02 - 01),
                date!(2027 - 01 - 31),
                None,
            ),
            (
                "2028-02",
                date!(2028 - 02 - 01),
                date!(2028 - 02 - 29),
                Some(date!(2028 - 01 - 31)),
            ),
        ] {
            let period = Period::parse(text).unwrap();
            assert_eq!(period.span(january), Span { from, to }, "{text}");
            let month_before = period.month_before(january).map(|span| span.to);
            assert_eq!(month_before, before, "{text}");
        }
    }

    #[test]
    fn a_period_is_one_of_the_choices_or_a_month() {
        for text in [
            "this_month",
            "last_month",
            "this_year",
            "last_12_months",
            "2026-05",
        ] {
            assert_eq!(Period::parse(text).unwrap().to_string(), text);
        }
        for text in [
            "",
            "2026",
            "2026-13",
            "2026-00",
            "2026-5",
            "+026-05",
            "1999-01",
            "2101-01",
            "2026-05-01",
        ] {
            assert_eq!(Period::parse(text), None, "{text}");
        }
    }
}
