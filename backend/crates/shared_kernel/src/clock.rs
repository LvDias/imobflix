use time::{Date, Duration, OffsetDateTime, UtcOffset};

// shortcut: fixed UTC-3, Brazil has had no daylight saving since 2019; use a time zone database if it comes back
const SAO_PAULO: UtcOffset = match UtcOffset::from_hms(-3, 0, 0) {
    Ok(offset) => offset,
    Err(_) => panic!("invalid offset"),
};

#[allow(clippy::disallowed_methods)]
pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc().truncate_to_microsecond()
}

pub fn business_date(instant: OffsetDateTime) -> Date {
    instant.to_offset(SAO_PAULO).date()
}

pub fn next_business_day_start(instant: OffsetDateTime) -> OffsetDateTime {
    (business_date(instant) + Duration::DAY)
        .midnight()
        .assume_offset(SAO_PAULO)
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    #[test]
    fn business_day_turns_at_midnight_in_sao_paulo() {
        for (instant, day, next_start) in [
            (
                datetime!(2026-12-22 02:59:59.999999 UTC),
                date!(2026 - 12 - 21),
                datetime!(2026-12-22 03:00 UTC),
            ),
            (
                datetime!(2026-12-22 03:00 UTC),
                date!(2026 - 12 - 22),
                datetime!(2026-12-23 03:00 UTC),
            ),
            (
                datetime!(2027-01-01 01:00 UTC),
                date!(2026 - 12 - 31),
                datetime!(2027-01-01 03:00 UTC),
            ),
        ] {
            assert_eq!(business_date(instant), day, "{instant}");
            assert_eq!(next_business_day_start(instant), next_start, "{instant}");
        }
    }

    #[test]
    fn now_drops_sub_microsecond_digits() {
        assert_eq!(now().nanosecond() % 1_000, 0);
    }
}
