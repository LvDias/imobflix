use std::fmt;

use time::{Date, Duration, OffsetDateTime, UtcOffset};

const SAO_PAULO: UtcOffset = match UtcOffset::from_hms(-3, 0, 0) {
    Ok(offset) => offset,
    Err(_) => panic!("invalid offset"),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsagePeriod {
    start: Date,
}

impl UsagePeriod {
    pub fn containing(instant: OffsetDateTime) -> Self {
        let date = instant.to_offset(SAO_PAULO).date();
        Self {
            start: date - Duration::days(i64::from(date.day()) - 1),
        }
    }

    pub fn start(self) -> Date {
        self.start
    }
}

impl fmt::Display for UsagePeriod {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}",
            self.start.year(),
            u8::from(self.start.month())
        )
    }
}

#[cfg(test)]
mod tests {
    use time::format_description::well_known::Rfc3339;

    use super::*;

    #[test]
    fn month_turns_at_midnight_in_sao_paulo() {
        for (instant, period) in [
            ("2026-12-01T02:59:59.999999Z", "2026-11"),
            ("2026-12-01T03:00:00Z", "2026-12"),
            ("2027-01-01T02:59:59Z", "2026-12"),
            ("2027-01-01T03:00:00Z", "2027-01"),
            ("2028-02-29T12:00:00Z", "2028-02"),
            ("2028-03-01T02:00:00Z", "2028-02"),
        ] {
            let result = UsagePeriod::containing(OffsetDateTime::parse(instant, &Rfc3339).unwrap());

            assert_eq!(result.to_string(), period, "{instant}");
            assert_eq!(result.start().day(), 1, "{instant}");
        }
    }
}
