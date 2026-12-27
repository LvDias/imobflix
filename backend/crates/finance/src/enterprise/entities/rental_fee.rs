use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{AWAITED_COMMISSION_DAYS, PAYMENT_DAYS};
use crate::enterprise::value_objects::{RentalFeeKind, RentalFeeStatus};

/// What a record of the months of a rental is worth now for the broker. There is no field for the rent, which
/// belongs to the landlord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarnedFee {
    pub record_id: Uuid,
    pub kind: RentalFeeKind,
    pub property_code: String,
    pub month: Date,
    pub happened_on: Date,
    pub amount_cents: i64,
}

const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

impl RentalFeeKind {
    const fn text(self) -> &'static str {
        match self {
            Self::Administration => "Taxa de administração",
            Self::Brokerage => "Comissão da locação",
        }
    }

    /// An entry only keeps the kind in its text, so one that was rewritten counts as an administration fee.
    pub fn of_entry(description: &str) -> Self {
        match description.starts_with(Self::Brokerage.text()) {
            true => Self::Brokerage,
            false => Self::Administration,
        }
    }

    /// How far from it an income of the same amount may be the same money. The brokerage may also be the commission
    /// of a deal, planned for another day.
    pub const fn similar_within_days(self) -> i64 {
        match self {
            Self::Administration => PAYMENT_DAYS,
            Self::Brokerage => AWAITED_COMMISSION_DAYS,
        }
    }
}

impl EarnedFee {
    pub fn description(&self) -> String {
        let what = self.kind.text();
        let month = MONTHS[usize::from(u8::from(self.month.month())) - 1];
        let year = self.month.year();
        format!("{what}, {}, {month} de {year}", self.property_code)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RentalFeeRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// The receipt, the deduction or the fee that earned it.
    pub record_id: Uuid,
    pub rental_id: Uuid,
    pub status: RentalFeeStatus,
    /// None in a confirmed one: the person said that the money was already in the finance.
    pub book_id: Option<Uuid>,
    /// What it was worth when the person answered.
    pub amount_cents: Option<i64>,
    pub reviewed_at: Option<OffsetDateTime>,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RentalFee(RentalFeeRecord);

impl RentalFee {
    pub fn restore(record: RentalFeeRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &RentalFeeRecord {
        &self.0
    }

    /// After a change in the rental. Always a new version, so that an answer over what was read before is refused.
    pub fn reconciled(&self, worth_cents: i64) -> Self {
        let status = match self.0.status {
            RentalFeeStatus::Discarded => RentalFeeStatus::Discarded,
            RentalFeeStatus::Cancelled | RentalFeeStatus::ToReview => waiting(worth_cents),
            RentalFeeStatus::Confirmed | RentalFeeStatus::Issue => {
                match self.0.amount_cents == Some(worth_cents) {
                    true => RentalFeeStatus::Confirmed,
                    false => RentalFeeStatus::Issue,
                }
            }
        };
        self.changed(RentalFeeRecord {
            status,
            ..self.0.clone()
        })
    }

    pub fn confirmed(
        &self,
        book_id: Option<Uuid>,
        worth_cents: i64,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        self.ensure(RentalFeeStatus::ToReview)?;
        Ok(self.changed(RentalFeeRecord {
            status: RentalFeeStatus::Confirmed,
            book_id,
            amount_cents: Some(worth_cents),
            reviewed_at: Some(now),
            ..self.0.clone()
        }))
    }

    pub fn discarded(&self, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        self.ensure(RentalFeeStatus::ToReview)?;
        Ok(self.changed(RentalFeeRecord {
            status: RentalFeeStatus::Discarded,
            reviewed_at: Some(now),
            ..self.0.clone()
        }))
    }

    /// Of a discarded one, or of a confirmed one that has nothing in the book: said by mistake to be already there,
    /// or with its entry removed.
    pub fn back_to_review(&self, worth_cents: i64, has_entry: bool) -> Result<Self, UseCaseError> {
        if has_entry || self.0.status != RentalFeeStatus::Confirmed {
            self.ensure(RentalFeeStatus::Discarded)?;
        }
        Ok(self.changed(RentalFeeRecord {
            status: waiting(worth_cents),
            book_id: None,
            amount_cents: None,
            reviewed_at: None,
            ..self.0.clone()
        }))
    }

    /// The person already corrected the book, and the next change is measured from here.
    pub fn resolved(&self, worth_cents: i64, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        self.ensure(RentalFeeStatus::Issue)?;
        Ok(self.changed(RentalFeeRecord {
            status: RentalFeeStatus::Confirmed,
            amount_cents: Some(worth_cents),
            reviewed_at: Some(now),
            ..self.0.clone()
        }))
    }

    fn ensure(&self, expected: RentalFeeStatus) -> Result<(), UseCaseError> {
        if self.0.status == expected {
            return Ok(());
        }
        let message = match self.0.status {
            RentalFeeStatus::Cancelled => "Esta taxa mudou na locação e não vale mais nada.",
            _ => "Esta taxa já foi revisada.",
        };
        Err(UseCaseError::Refused(message.into()))
    }

    fn changed(&self, record: RentalFeeRecord) -> Self {
        Self(RentalFeeRecord {
            version: self.0.version + 1,
            ..record
        })
    }
}

fn waiting(worth_cents: i64) -> RentalFeeStatus {
    match worth_cents {
        0 => RentalFeeStatus::Cancelled,
        _ => RentalFeeStatus::ToReview,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    const NOW: OffsetDateTime = datetime!(2027-02-10 12:00 UTC);

    fn waiting_fee() -> RentalFee {
        RentalFee::restore(RentalFeeRecord {
            id: Uuid::now_v7(),
            workspace_id: Uuid::now_v7(),
            record_id: Uuid::now_v7(),
            rental_id: Uuid::now_v7(),
            status: RentalFeeStatus::ToReview,
            book_id: None,
            amount_cents: None,
            reviewed_at: None,
            version: 1,
        })
    }

    #[test]
    fn the_entry_says_the_kind_the_code_and_the_month_and_nobody() {
        let mut fee = EarnedFee {
            record_id: Uuid::now_v7(),
            kind: RentalFeeKind::Administration,
            property_code: "IM-0042".into(),
            month: date!(2027 - 01 - 01),
            happened_on: date!(2027 - 02 - 10),
            amount_cents: 12_903,
        };
        assert_eq!(
            fee.description(),
            "Taxa de administração, IM-0042, janeiro de 2027"
        );
        fee.kind = RentalFeeKind::Brokerage;
        fee.month = date!(2026 - 12 - 01);
        assert_eq!(
            fee.description(),
            "Comissão da locação, IM-0042, dezembro de 2026"
        );
    }

    #[test]
    fn a_change_moves_what_waits_and_never_what_was_answered() {
        let waiting = waiting_fee();
        let status = |fee: &RentalFee| fee.record().status;
        let gone = waiting.reconciled(0);
        assert_eq!(status(&gone), RentalFeeStatus::Cancelled);
        assert_eq!(status(&gone.reconciled(100)), RentalFeeStatus::ToReview);
        let discarded = waiting.discarded(NOW).unwrap();
        assert_eq!(
            status(&discarded.reconciled(100)),
            RentalFeeStatus::Discarded
        );
        let restored = discarded.back_to_review(0, false).unwrap();
        assert_eq!(status(&restored), RentalFeeStatus::Cancelled);

        let confirmed = waiting.confirmed(None, 5_000, NOW).unwrap();
        assert_eq!(
            status(&confirmed.reconciled(5_000)),
            RentalFeeStatus::Confirmed
        );
        let issue = confirmed.reconciled(0);
        assert_eq!(status(&issue), RentalFeeStatus::Issue);
        assert_eq!(issue.record().amount_cents, Some(5_000));
        assert_eq!(status(&issue.reconciled(5_000)), RentalFeeStatus::Confirmed);
        let resolved = issue.resolved(0, NOW).unwrap();
        assert_eq!(resolved.record().amount_cents, Some(0));
        assert_eq!(status(&resolved.reconciled(0)), RentalFeeStatus::Confirmed);
        assert_eq!(status(&resolved.reconciled(1)), RentalFeeStatus::Issue);
    }

    #[test]
    fn a_confirmed_one_without_an_entry_waits_again_as_if_nobody_had_answered() {
        let confirmed = waiting_fee()
            .confirmed(Some(Uuid::now_v7()), 5_000, NOW)
            .unwrap();
        let back = confirmed.back_to_review(4_000, false).unwrap();
        let expected = RentalFeeRecord {
            status: RentalFeeStatus::ToReview,
            book_id: None,
            amount_cents: None,
            reviewed_at: None,
            version: 3,
            ..confirmed.record().clone()
        };
        assert_eq!(back.record(), &expected);
    }

    #[test]
    fn every_change_is_a_new_version_also_one_that_changes_nothing_else() {
        let fee = waiting_fee();
        assert_eq!(fee.reconciled(100).record().version, 2);
        assert_eq!(fee.discarded(NOW).unwrap().record().version, 2);
    }

    #[test]
    fn an_answer_is_refused_when_the_review_is_in_another_state() {
        let fee = waiting_fee();
        let gone = fee.reconciled(0);
        let confirmed = fee.confirmed(None, 100, NOW).unwrap();
        let discarded = fee.discarded(NOW).unwrap();
        for refused in [
            gone.confirmed(None, 100, NOW),
            gone.discarded(NOW),
            confirmed.confirmed(None, 100, NOW),
            confirmed.discarded(NOW),
            confirmed.back_to_review(100, true),
            confirmed.resolved(100, NOW),
            discarded.confirmed(None, 100, NOW),
            confirmed.reconciled(0).back_to_review(100, false),
            fee.back_to_review(100, false),
            fee.resolved(100, NOW),
        ] {
            assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        }
    }
}
