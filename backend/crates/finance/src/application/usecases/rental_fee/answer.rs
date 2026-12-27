use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{RentalFeeDesk, RentalFeeDetails, changed};
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{RentalFee, RentalFeeRecord};
use crate::enterprise::value_objects::RentalFeeStatus;

/// None of them touches an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RentalFeeAnswer {
    Discarded,
    ToReview,
    /// The money was already in the finance. With the amount that the person saw, as `Resolved`.
    AlreadyRecorded(i64),
    Resolved(i64),
}

impl RentalFeeAnswer {
    /// The answer that was lost on the way, sent again.
    fn is_done(self, record: &RentalFeeRecord) -> bool {
        match self {
            Self::Discarded => record.status == RentalFeeStatus::Discarded,
            Self::ToReview => record.status == RentalFeeStatus::ToReview,
            Self::AlreadyRecorded(cents) => {
                record.status == RentalFeeStatus::Confirmed
                    && record.book_id.is_none()
                    && record.amount_cents == Some(cents)
            }
            Self::Resolved(cents) => {
                record.status == RentalFeeStatus::Confirmed && record.amount_cents == Some(cents)
            }
        }
    }
}

pub struct AnswerRentalFeeRequest {
    pub id: Uuid,
    pub answer: RentalFeeAnswer,
    pub now: OffsetDateTime,
}

pub struct AnswerRentalFeeUseCase {
    desk: RentalFeeDesk,
}

impl AnswerRentalFeeUseCase {
    pub fn new(desk: RentalFeeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AnswerRentalFeeRequest,
    ) -> Result<RentalFeeDetails, UseCaseError> {
        actor.require_change()?;
        let (before, _) = self.desk.find(actor, request.id).await?;
        if request.answer.is_done(before.record()) {
            return self.desk.read(actor, request.id).await;
        }
        let earned = self.desk.worth_now(&before).await?;
        let worth_cents = earned.map_or(0, |earned| earned.amount_cents);
        let after = match request.answer {
            RentalFeeAnswer::Discarded => before.discarded(request.now)?,
            RentalFeeAnswer::ToReview => {
                before.back_to_review(worth_cents, self.has_entry(&before).await?)?
            }
            RentalFeeAnswer::AlreadyRecorded(_) => {
                before.confirmed(None, worth_cents, request.now)?
            }
            RentalFeeAnswer::Resolved(_) => before.resolved(worth_cents, request.now)?,
        };
        if let RentalFeeAnswer::AlreadyRecorded(seen) | RentalFeeAnswer::Resolved(seen) =
            request.answer
            && seen != worth_cents
        {
            return Err(changed());
        }
        let nothing = EntryBatch::new(actor);
        self.desk
            .save(actor, &before, &after, &nothing, None)
            .await?;
        self.desk.read(actor, request.id).await
    }

    async fn has_entry(&self, fee: &RentalFee) -> Result<bool, UseCaseError> {
        let record = fee.record();
        let entries = self
            .desk
            .rental_fee_repository
            .entry_dates(record.workspace_id, &[record.id])
            .await?;
        Ok(!entries.is_empty())
    }
}
