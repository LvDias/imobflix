pub mod answer;
pub mod confirm;
pub mod list;
pub mod reconcile;

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::RentalFeeDirectory;
use crate::application::repositories::traits::{
    EntryListRepository, EntryRepository, RentalFeeChange, RentalFeeRepository,
};
use crate::enterprise::entities::{Book, EarnedFee, RentalFee};

pub struct RentalFeeDetails {
    pub fee: RentalFee,
    /// None when the record does not exist any more.
    pub earned: Option<EarnedFee>,
    pub book: Option<Book>,
    /// None without an entry in the book, or after it was removed there.
    pub entry_on: Option<Date>,
}

#[derive(Clone)]
pub struct RentalFeeDesk {
    pub(crate) book_access: BookAccess,
    pub(crate) entry_repository: Arc<dyn EntryRepository>,
    pub(crate) entry_list_repository: Arc<dyn EntryListRepository>,
    pub(crate) rental_fee_repository: Arc<dyn RentalFeeRepository>,
    pub(crate) rentals: Arc<dyn RentalFeeDirectory>,
}

impl RentalFeeDesk {
    async fn find(&self, actor: &Actor, id: Uuid) -> Result<(RentalFee, Vec<Book>), UseCaseError> {
        let books = self.book_access.list_business(actor).await?;
        let fee = self
            .rental_fee_repository
            .find(actor.workspace_id(), id)
            .await?
            .filter(|fee| {
                let book_id = fee.record().book_id;
                book_id.is_none_or(|id| books.iter().any(|book| book.id() == id))
            })
            .ok_or(UseCaseError::NotFound("rental fee"))?;
        Ok((fee, books))
    }

    async fn read(&self, actor: &Actor, id: Uuid) -> Result<RentalFeeDetails, UseCaseError> {
        let (fee, books) = self.find(actor, id).await?;
        let mut details = self.details(actor, &books, vec![fee]).await?;
        details.pop().ok_or(UseCaseError::NotFound("rental fee"))
    }

    async fn earned(
        &self,
        workspace_id: Uuid,
        fees: &[RentalFee],
    ) -> Result<HashMap<Uuid, EarnedFee>, UseCaseError> {
        let ids: Vec<Uuid> = fees.iter().map(|fee| fee.record().record_id).collect();
        let earned = self.rentals.earned(workspace_id, &ids).await?;
        Ok(earned
            .into_iter()
            .map(|earned| (earned.record_id, earned))
            .collect())
    }

    /// Always read after the review: a change in the rental that comes later gives the review a new version.
    async fn worth_now(&self, fee: &RentalFee) -> Result<Option<EarnedFee>, UseCaseError> {
        let record = fee.record();
        let mut earned = self
            .earned(record.workspace_id, std::slice::from_ref(fee))
            .await?;
        Ok(earned.remove(&record.record_id))
    }

    async fn details(
        &self,
        actor: &Actor,
        books: &[Book],
        fees: Vec<RentalFee>,
    ) -> Result<Vec<RentalFeeDetails>, UseCaseError> {
        if fees.is_empty() {
            return Ok(Vec::new());
        }
        let workspace_id = actor.workspace_id();
        let mut earned = self.earned(workspace_id, &fees).await?;
        let ids: Vec<Uuid> = fees.iter().map(|fee| fee.record().id).collect();
        let dates = self.rental_fee_repository.entry_dates(workspace_id, &ids);
        let dates: HashMap<Uuid, Date> = dates.await?.into_iter().collect();
        Ok(fees
            .into_iter()
            .map(|fee| {
                let record = fee.record();
                let mut opened = books.iter();
                RentalFeeDetails {
                    earned: earned.remove(&record.record_id),
                    book: opened
                        .find(|book| Some(book.id()) == record.book_id)
                        .cloned(),
                    entry_on: dates.get(&record.id).copied(),
                    fee,
                }
            })
            .collect())
    }

    async fn save(
        &self,
        actor: &Actor,
        before: &RentalFee,
        after: &RentalFee,
        batch: &EntryBatch,
        action: Option<&Action>,
    ) -> Result<(), UseCaseError> {
        let event = audit::updated(
            actor,
            FinanceEntity::RentalFee,
            before.record().id,
            audit_fields(before),
            audit_fields(after),
        )?;
        self.rental_fee_repository
            .save(&RentalFeeChange {
                before,
                after,
                batch,
                action,
                event: Some(&event),
            })
            .await
    }
}

/// The person answered over another amount, and has to see the one of now.
fn changed() -> UseCaseError {
    UseCaseError::Conflict("rental fee".into())
}

fn audit_fields(fee: &RentalFee) -> Vec<AuditField> {
    let record = fee.record();
    vec![
        AuditField::shown("status", record.status.as_str()),
        AuditField::shown(
            "book_id",
            Value::from(record.book_id.map(|id| id.to_string())),
        ),
        AuditField::shown("amount_cents", record.amount_cents),
    ]
}
