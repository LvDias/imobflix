use time::OffsetDateTime;
use uuid::Uuid;

pub const QUESTIONS_A_DAY: i64 = 30;

/// Monthly, in millionths of a dollar. A person has the ceiling of an account, added across
/// every account where they ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ceilings {
    pub everyone: i64,
    pub account: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Spent {
    pub everyone: i64,
    pub account: i64,
    pub person: i64,
    /// Other questions of this person, in every account.
    pub questions_today: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reached {
    Day,
    Everyone,
    Account,
    Person,
}

impl Ceilings {
    #[cfg(test)]
    pub const ROOMY: Self = Self {
        everyone: 1_000_000,
        account: 1_000_000,
    };

    pub fn reached(&self, spent: &Spent, reserve: i64) -> Option<Reached> {
        if spent.questions_today >= QUESTIONS_A_DAY {
            return Some(Reached::Day);
        }
        [
            (Reached::Everyone, spent.everyone, self.everyone),
            (Reached::Account, spent.account, self.account),
            (Reached::Person, spent.person, self.account),
        ]
        .into_iter()
        .find(|(_, spent, ceiling)| spent + reserve > *ceiling)
        .map(|(reached, _, _)| reached)
    }
}

/// Without `output` nobody knows how much was answered: it costs the most it could.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: i64,
    pub cache_write: i64,
    pub cache_read: i64,
    pub output: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCall {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub answer_id: Uuid,
    pub model: &'static str,
    pub reserved: i64,
    pub started_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reserve_that_passes_any_ceiling_is_refused_and_one_that_fits_exactly_is_not() {
        let ceilings = Ceilings {
            everyone: 100,
            account: 50,
        };
        let spent = |everyone, account, person, questions_today| Spent {
            everyone,
            account,
            person,
            questions_today,
        };
        for (spent, expected) in [
            (spent(90, 40, 40, 29), None),
            (spent(91, 0, 0, 0), Some(Reached::Everyone)),
            (spent(41, 41, 0, 0), Some(Reached::Account)),
            (spent(41, 0, 41, 0), Some(Reached::Person)),
            (spent(0, 0, 0, 30), Some(Reached::Day)),
        ] {
            assert_eq!(ceilings.reached(&spent, 10), expected, "{spent:?}");
        }
    }
}
