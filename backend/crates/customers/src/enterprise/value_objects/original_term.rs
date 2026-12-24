use time::{Date, Duration, OffsetDateTime};

/// Luan confirmed the 30 days, and the legal review still confirms them. Nothing else repeats this number.
pub const DAYS_KEPT: i64 = 30;
/// Time to notice a wrong copy while the original still exists.
const DAYS_AFTER_THE_CHECK: i64 = 7;

/// The copy of the agency goes from the 31st day on: who left before this day.
pub fn left_before(today: Date) -> Date {
    today - Duration::days(DAYS_KEPT)
}

pub fn checked_until(now: OffsetDateTime) -> OffsetDateTime {
    now - Duration::days(DAYS_AFTER_THE_CHECK)
}

/// Time to undo the decision to go on without a file, whole and never only the end of a day.
const BEFORE_A_LOSS_HOLDS: Duration = Duration::DAY;

pub fn loss_holds_from(decided_at: OffsetDateTime) -> OffsetDateTime {
    decided_at + BEFORE_A_LOSS_HOLDS
}

/// The losses decided until then already hold.
pub fn loss_decided_until(now: OffsetDateTime) -> OffsetDateTime {
    now - BEFORE_A_LOSS_HOLDS
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn the_original_is_there_on_day_30_and_goes_on_day_31() {
        for (left_on, day_30, day_31) in [
            (
                date!(2026 - 12 - 10),
                date!(2027 - 01 - 09),
                date!(2027 - 01 - 10),
            ),
            (
                date!(2028 - 02 - 01),
                date!(2028 - 03 - 02),
                date!(2028 - 03 - 03),
            ),
        ] {
            assert!(left_on >= left_before(day_30));
            assert!(left_on < left_before(day_31));
        }
    }
}
