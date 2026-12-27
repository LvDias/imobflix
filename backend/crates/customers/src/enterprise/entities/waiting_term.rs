use time::{Date, Duration};

/// Luan confirmed the 90 days, and the legal review still confirms all of them. Nothing else repeats
/// these numbers.
const DAYS_WAITING: i64 = 90;
const DAYS_OF_WARNING: i64 = 7;
/// Until the 90th day the agency still finds who asks for something about their data, arrived or not: who left
/// this day or later.
pub fn found_since(today: Date) -> Date {
    today - Duration::days(DAYS_WAITING)
}

/// Before the end. The one of the departure goes out with it.
const NOTICES: [i64; 3] = [1, DAYS_OF_WARNING, 30];
/// For who the e-mail never reaches: day 120.
const DAYS_PAST_THE_END: i64 = 30;
const DAYS_REFUSED: i64 = 3;

/// How long the documents of one customer wait for a broker without an individual account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingTerm {
    /// The day the customer left the agency.
    pub left_on: Date,
    pub told_days: Option<i64>,
    pub refused_since: Option<Date>,
    pub warned_on: Option<Date>,
    /// Since `refused_since`: the days the e-mail was refused for this person alone, and the ones
    /// nothing went out for anybody.
    pub refused_days: i64,
    pub days_without_provider: i64,
}

impl WaitingTerm {
    /// Of who was not told anything yet.
    pub fn since(left_on: Date) -> Self {
        Self {
            left_on,
            told_days: None,
            refused_since: None,
            warned_on: None,
            refused_days: 0,
            days_without_provider: 0,
        }
    }

    /// The documents still arrive on this day. Nobody gets less than 7 days from the warning, also
    /// who was already waiting when this was turned on.
    pub fn last_day(&self, today: Date) -> Date {
        let warned_on = self.warned_on.unwrap_or(today);
        self.end().max(warned_on + Duration::days(DAYS_OF_WARNING))
    }

    fn end(&self) -> Date {
        self.left_on + Duration::days(DAYS_WAITING)
    }

    /// In days before the end. One late notice does not bring the earlier ones.
    pub fn due_notice(&self, today: Date) -> Option<i64> {
        let left = (self.last_day(today) - today).whole_days();
        if left < 0 {
            return None;
        }
        NOTICES
            .into_iter()
            .find(|days| left <= *days)
            .filter(|days| self.told_days.is_none_or(|told| *days < told))
    }

    pub fn is_warning(days: i64) -> bool {
        days <= DAYS_OF_WARNING
    }

    /// Whether the documents are erased today.
    pub fn is_over(&self, today: Date) -> bool {
        if self.warned_on.is_some() {
            return today > self.last_day(today);
        }
        let Some(refused_since) = self.refused_since else {
            return false;
        };
        let promised = self
            .end()
            .max(refused_since + Duration::days(DAYS_OF_WARNING));
        let limit = promised + Duration::days(DAYS_PAST_THE_END + self.days_without_provider);
        self.refused_days >= DAYS_REFUSED && today >= limit
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    /// Day 90 is 2027-01-18, across the turn of the year.
    const LEFT_ON: Date = date!(2026 - 10 - 20);

    fn day(number: i64) -> Date {
        LEFT_ON + Duration::days(number)
    }

    fn waiting() -> WaitingTerm {
        WaitingTerm::since(LEFT_ON)
    }

    #[test]
    fn the_notices_come_30_7_and_1_days_before_the_end() {
        let mut term = waiting();
        let mut told = Vec::new();
        for number in 0..=95 {
            if let Some(days) = term.due_notice(day(number)) {
                told.push((number, days));
                term.told_days = Some(days);
                if WaitingTerm::is_warning(days) {
                    term.warned_on = term.warned_on.or(Some(day(number)));
                }
            }
        }
        assert_eq!(told, [(60, 30), (83, 7), (89, 1)]);
        assert_eq!(term.last_day(day(89)), date!(2027 - 01 - 18));
        assert!(!term.is_over(day(90)));
        assert!(term.is_over(day(91)));
    }

    #[test]
    fn nobody_loses_the_documents_without_7_days_of_warning() {
        let term = waiting();
        assert!(!term.is_over(day(200)));
        assert_eq!(term.due_notice(day(200)), Some(7));
        assert_eq!(term.last_day(day(200)), day(207));
        let warned = WaitingTerm {
            warned_on: Some(day(200)),
            told_days: Some(7),
            ..term
        };
        assert_eq!(warned.due_notice(day(205)), None);
        assert_eq!(warned.due_notice(day(206)), Some(1));
        assert!(!warned.is_over(day(207)));
        assert!(warned.is_over(day(208)));
    }

    #[test]
    fn who_the_e_mail_never_reaches_waits_until_day_120() {
        let refused = |since, refused_days, days_without_provider| WaitingTerm {
            refused_since: Some(day(since)),
            refused_days,
            days_without_provider,
            ..waiting()
        };
        assert!(!refused(83, 37, 0).is_over(day(119)));
        assert!(refused(83, 38, 0).is_over(day(120)));
        assert!(!refused(83, 2, 0).is_over(day(121)), "three days of trying");
        assert!(!refused(83, 34, 4).is_over(day(123)));
        assert!(refused(83, 34, 4).is_over(day(124)));
        assert!(!refused(200, 3, 0).is_over(day(236)), "already waiting");
        assert!(refused(200, 3, 0).is_over(day(237)));
    }
}
