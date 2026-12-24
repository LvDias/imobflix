use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{OwnData, PersonEvent, SecondFactor, User};

pub struct DataCopy<'a> {
    pub user: &'a User,
    pub second_factor: Option<(Uuid, SecondFactor)>,
    pub events: Vec<PersonEvent>,
    pub at: OffsetDateTime,
}

#[async_trait]
pub trait OwnDataRepository: Send + Sync {
    async fn last_sensitive_change(
        &self,
        user_id: Uuid,
    ) -> Result<Option<OffsetDateTime>, UseCaseError>;

    async fn read(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<OwnData>, UseCaseError>;

    /// `false` when the password changed or the code was spent meanwhile.
    async fn record(&self, copy: DataCopy<'_>) -> Result<bool, UseCaseError>;
}
