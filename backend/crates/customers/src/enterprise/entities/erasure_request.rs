use shared_kernel::clock;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::DataBlock;

/// Provisional: the legal review and Luan still confirm both. Nothing else repeats these numbers.
const DAYS_TO_CONTEST: i64 = 5;
const DAYS_TO_ATTACH: i64 = 10;
const DAYS_OF_WARNING: i64 = 2;
const DAYS_TO_ANSWER_AFTER_LEAVING: i64 = 10;
const DAYS_BETWEEN_REMINDERS: i64 = 5;
const DAYS_UNTIL_LATE: i64 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureTarget {
    Contact,
    Block(DataBlock),
    File(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureStatus {
    Open,
    Applied,
    Cancelled,
    /// Contested, and the written request of the person never came.
    Fallen,
}

impl ErasureStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Applied => "applied",
            Self::Cancelled => "cancelled",
            Self::Fallen => "fallen",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Open, Self::Applied, Self::Cancelled, Self::Fallen]
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

impl ErasureTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::Block(_) => "block",
            Self::File(_) => "file",
        }
    }
}

/// Told on this day or before, the question about a closing is told again today.
pub fn reminds_questions_told_until(now: OffsetDateTime) -> Date {
    clock::business_date(now) - Duration::days(DAYS_BETWEEN_REMINDERS)
}

pub fn is_question_late(since: OffsetDateTime, now: OffsetDateTime) -> bool {
    clock::business_date(now) - clock::business_date(since) >= Duration::days(DAYS_UNTIL_LATE)
}

/// What the routine does with an open request now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureStep {
    Wait,
    Apply,
    Fall,
}

/// The agency asks to erase what a broker brought, because the person concerned asked for it.
/// The days are whole days of Sao Paulo, and the last one still counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureTerms {
    pub contest_until: Date,
    pub attach_until: Option<Date>,
    pub is_attached: bool,
}

/// The last day for a broker who leaves today to answer what was already asked (criterion 72).
pub fn answered_after_leaving_until(today: Date) -> Date {
    today + Duration::days(DAYS_TO_ANSWER_AFTER_LEAVING)
}

/// The last day for the agency to attach the written request, contested now.
pub fn contested_attach_until(now: OffsetDateTime) -> Date {
    clock::business_date(now) + Duration::days(DAYS_TO_ATTACH)
}

impl ErasureTerms {
    pub fn starting(now: OffsetDateTime, is_attached: bool) -> Self {
        Self {
            contest_until: clock::business_date(now) + Duration::days(DAYS_TO_CONTEST),
            attach_until: None,
            is_attached,
        }
    }

    pub fn is_contested(&self) -> bool {
        self.attach_until.is_some()
    }

    pub fn can_contest(&self, now: OffsetDateTime) -> bool {
        !self.is_contested() && clock::business_date(now) <= self.contest_until
    }

    pub fn contested(&self, now: OffsetDateTime) -> Self {
        Self {
            attach_until: Some(contested_attach_until(now)),
            ..self.clone()
        }
    }

    /// Then attaching erases at the next run of the routine, as asking for it does.
    pub fn attaching_takes_the_password(&self, now: OffsetDateTime) -> bool {
        clock::business_date(now) > self.contest_until
    }

    pub fn can_attach(&self, now: OffsetDateTime) -> bool {
        !self.is_attached
            && self
                .attach_until
                .is_none_or(|until| clock::business_date(now) <= until)
    }

    pub fn is_ending(&self, now: OffsetDateTime) -> bool {
        !self.is_attached
            && self.attach_until.is_some_and(|until| {
                clock::business_date(now) >= until - Duration::days(DAYS_OF_WARNING)
            })
    }

    /// Always after the days to contest: contesting or attaching early never brings it forward.
    pub fn step(&self, now: OffsetDateTime) -> ErasureStep {
        let today = clock::business_date(now);
        if today <= self.contest_until {
            return ErasureStep::Wait;
        }
        match self.attach_until {
            None => ErasureStep::Apply,
            Some(_) if self.is_attached => ErasureStep::Apply,
            Some(until) if today > until => ErasureStep::Fall,
            Some(_) => ErasureStep::Wait,
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const ASKED: OffsetDateTime = datetime!(2026-12-28 23:30 -3);

    fn after(days: i64) -> OffsetDateTime {
        ASKED + Duration::days(days)
    }

    #[test]
    fn it_applies_on_the_day_after_the_last_one_to_contest_also_across_the_year() {
        let terms = ErasureTerms::starting(ASKED, false);
        let last = after(DAYS_TO_CONTEST);
        assert!(terms.can_contest(last));
        assert_eq!(terms.step(last), ErasureStep::Wait);
        let next = last + Duration::minutes(30);
        assert!(!terms.can_contest(next));
        assert_eq!(terms.step(next), ErasureStep::Apply);
        assert_eq!(terms.contest_until.year(), 2027);
    }

    #[test]
    fn contested_it_waits_for_the_document_and_falls_the_day_after_the_term() {
        let contested_at = after(1);
        let terms = ErasureTerms::starting(ASKED, false).contested(contested_at);
        assert!(!terms.can_contest(contested_at));
        let last = contested_at + Duration::days(DAYS_TO_ATTACH);
        assert!(terms.can_attach(last));
        assert_eq!(terms.step(last), ErasureStep::Wait);
        let next = last + Duration::minutes(30);
        assert!(!terms.can_attach(next));
        assert_eq!(terms.step(next), ErasureStep::Fall);
        let attached = ErasureTerms {
            is_attached: true,
            ..terms
        };
        assert_eq!(attached.step(next), ErasureStep::Apply);
        assert!(!attached.can_attach(last));
    }

    #[test]
    fn a_document_sent_early_never_shortens_the_days_of_the_broker() {
        let asked = ErasureTerms::starting(ASKED, true);
        for terms in [asked.clone(), asked.contested(after(0))] {
            assert_eq!(terms.step(after(DAYS_TO_CONTEST)), ErasureStep::Wait);
            assert_eq!(terms.step(after(DAYS_TO_CONTEST + 1)), ErasureStep::Apply);
        }
    }
}
