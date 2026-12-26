use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;

use crate::application::scope::Scope;

const MAX_MONTHS: usize = 24;

/// Both days count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    from: Date,
    to: Date,
}

impl Period {
    pub fn new(from: Date, to: Date) -> Result<Self, UseCaseError> {
        let period = Self { from, to };
        if from > to || period.months().len() > MAX_MONTHS {
            let message = "Escolha um período de até 24 meses.";
            return Err(UseCaseError::validation("period", message));
        }
        Ok(period)
    }

    pub fn from(self) -> Date {
        self.from
    }

    pub fn to(self) -> Date {
        self.to
    }

    /// As "2026-12", in order. Stops one past the limit.
    pub fn months(self) -> Vec<String> {
        let last = (self.to.year(), u8::from(self.to.month()));
        let mut next = (self.from.year(), u8::from(self.from.month()));
        let mut months = Vec::new();
        while next <= last && months.len() <= MAX_MONTHS {
            let (year, month) = next;
            months.push(format!("{year:04}-{month:02}"));
            next = if month == 12 {
                (year + 1, 1)
            } else {
                (year, month + 1)
            };
        }
        months
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// As they are now.
    OpenDealsByStage,
    ClosedDealsByMonth(Period),
    LostDealsByMonth(Period),
    LostDealsByReason(Option<Period>),
    /// Each customer once, by the source of the record: together they are the total of the list.
    ContactsBySource(Option<Period>),
    /// Of the first contact.
    ContactsByMonth(Period),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Total {
    pub count: u64,
    /// Of the deals, never the fee. Zero in customers.
    pub value_cents: i64,
    /// Deals that have no value, and so are not in `value_cents`.
    pub without_value: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The id of the stage, the month, or the code of the reason or of the source; "none" without a source.
    pub key: String,
    /// Only the stage has one: the account writes it.
    pub name: Option<String>,
    pub total: Total,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    pub groups: Vec<Group>,
    /// Lost before the day was kept. Only when a period is asked: without one they are in the groups.
    pub undated: Total,
    /// Only by month: the first one with anything that the person sees, also when it is out of the period.
    pub first_month: Option<String>,
}

/// The sums of the dashboards, over what the person sees in the lists.
#[async_trait]
pub trait NumberQuery: Send + Sync {
    /// By month, all of them come, whatever the period, except the ones without anything.
    async fn numbers(&self, scope: Scope, measure: Measure) -> Result<Numbers, UseCaseError>;
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_period_has_up_to_24_months_and_never_ends_before_it_starts() {
        let turn = Period::new(date!(2026 - 11 - 30), date!(2027 - 01 - 01)).unwrap();
        assert_eq!(turn.months(), ["2026-11", "2026-12", "2027-01"]);
        let day = date!(2026 - 12 - 25);
        assert_eq!(Period::new(day, day).unwrap().months(), ["2026-12"]);

        let whole = Period::new(date!(2025 - 01 - 31), date!(2026 - 12 - 01)).unwrap();
        assert_eq!(whole.months().len(), 24);
        for (from, to) in [
            (date!(2025 - 01 - 31), date!(2027 - 01 - 01)),
            (Date::MIN, Date::MAX),
            (day, date!(2026 - 12 - 24)),
        ] {
            assert!(Period::new(from, to).is_err(), "{from} {to}");
        }
    }
}
