use shared_kernel::clock;
use time::{Date, Duration, OffsetDateTime};

/// The longer of the two counts, with today.
pub const DAYS: i32 = 30;

/// Different offers before what is about to be shown, and how many of it are not in each count yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counted {
    pub today: i64,
    pub lately: i64,
    pub new_today: i64,
    pub new_lately: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    /// It opens tomorrow.
    Day,
    /// It opens when this many leave the 30 days.
    Days { leaving: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Numbers {
    pub per_day: u32,
    pub per_30_days: u32,
}

impl Counted {
    /// The longer wait wins, or the person would come back tomorrow for nothing.
    pub fn refusal(&self, numbers: Numbers) -> Option<Full> {
        let leaving = self.lately + self.new_lately - i64::from(numbers.per_30_days);
        if self.new_lately > 0 && leaving > 0 {
            return Some(Full::Days { leaving });
        }
        let is_past = self.today + self.new_today > i64::from(numbers.per_day);
        (self.new_today > 0 && is_past).then_some(Full::Day)
    }

    /// Whether this one gives the warning of the day, and the one of the 30 days: each at most once in a day.
    pub fn warnings(&self, numbers: Numbers) -> [bool; 2] {
        let after = self.lately + self.new_lately;
        let is_first_of_day = self.today == 0 && self.new_today > 0;
        [
            reaches_warning(self.today, self.today + self.new_today, numbers.per_day),
            reaches_warning(self.lately, after, numbers.per_30_days)
                || is_first_of_day && is_near(after, numbers.per_30_days),
        ]
    }
}

fn is_near(total: i64, number: u32) -> bool {
    total * 5 >= i64::from(number) * 4
}

/// 80% of the number, passed now.
pub fn reaches_warning(before: i64, after: i64, number: u32) -> bool {
    !is_near(before, number) && is_near(after, number)
}

/// Until the start of that day, in São Paulo.
pub fn wait_until(day: Date, now: OffsetDateTime) -> Duration {
    let tomorrow = clock::business_date(now) + Duration::DAY;
    clock::next_business_day_start(now) + (day - tomorrow) - now
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    const NUMBERS: Numbers = Numbers {
        per_day: 300,
        per_30_days: 3_000,
    };

    fn counted(today: i64, lately: i64, new: i64) -> Counted {
        Counted {
            today,
            lately,
            new_today: new,
            new_lately: new,
        }
    }

    #[test]
    fn the_number_itself_passes_and_one_more_does_not() {
        assert_eq!(counted(288, 288, 12).refusal(NUMBERS), None);
        assert_eq!(counted(289, 289, 12).refusal(NUMBERS), Some(Full::Day));
        let both = counted(289, 2_990, 12).refusal(NUMBERS);
        assert_eq!(both, Some(Full::Days { leaving: 2 }));
        assert_eq!(counted(300, 3_000, 0).refusal(NUMBERS), None);
        let seen_another_day = Counted {
            new_today: 1,
            ..counted(299, 3_000, 0)
        };
        assert_eq!(seen_another_day.refusal(NUMBERS), None);
    }

    #[test]
    fn who_stays_under_the_number_of_the_day_is_seen_on_the_9th_and_refused_on_the_11th() {
        let mut warned = Vec::new();
        for day in 1..=11 {
            let before = (day - 1) * 290;
            let is_refused = counted(0, before, 290).refusal(NUMBERS).is_some();
            assert_eq!(is_refused, day == 11, "{day}");
            for page in 0..29 {
                let count = counted(page * 10, before + page * 10, 10);
                if count.warnings(NUMBERS)[1] {
                    warned.push(day);
                }
            }
        }
        assert_eq!(warned, [9, 10, 11]);
    }

    #[test]
    fn the_wait_ends_at_midnight_of_sao_paulo() {
        let now = datetime!(2026-12-28 01:00 UTC);
        assert_eq!(wait_until(date!(2026 - 12 - 28), now), Duration::hours(2));
        assert_eq!(wait_until(date!(2026 - 12 - 30), now), Duration::hours(50));
    }
}
