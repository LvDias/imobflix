use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::Arriving;
use crate::enterprise::entities::WaitingTerm;

/// A package that still has documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waiting {
    pub package: Arriving,
    pub term: WaitingTerm,
}

#[async_trait]
pub trait WaitingTermRepository: Send + Sync {
    async fn waiting(&self) -> Result<Vec<Waiting>, UseCaseError>;

    /// Whether properties of theirs wait too.
    async fn has_properties(&self, user_id: Uuid) -> Result<bool, UseCaseError>;

    /// None: already sent today, or it is not time to try again.
    async fn claim_email(
        &self,
        user_id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError>;

    async fn accepted(
        &self,
        email_id: Uuid,
        package_ids: &[Uuid],
        days: i64,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The warning of 7 days did not go out.
    async fn refused(&self, package_ids: &[Uuid], day: Date) -> Result<(), UseCaseError>;

    /// The people not reached on this day that the operation has to know about: the first time of
    /// each one, and every day of the warning.
    async fn to_alert(&self, day: Date) -> Result<i64, UseCaseError>;

    async fn provider_worked(&self, day: Date) -> Result<(), UseCaseError>;

    /// The documents, the other protected data and the files, in every form, and the record of it.
    /// Nothing for who owns an individual account. Answers the files to delete.
    async fn erase_documents(
        &self,
        package: Arriving,
        day: Date,
    ) -> Result<Vec<String>, UseCaseError>;
}
