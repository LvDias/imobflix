use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::{Ceilings, ModelCall, Reached, Usage};

#[async_trait]
pub trait SpendRepository: Send + Sync {
    /// Adds and stores under one lock for everybody, so that calls at the same time never pass a
    /// ceiling. When a limit is reached nothing is stored.
    async fn reserve(
        &self,
        call: &ModelCall,
        ceilings: &Ceilings,
    ) -> Result<Option<Reached>, UseCaseError>;

    /// Only the first one counts, always in the day of the reserve. A call never settled stays
    /// charged by its reserve.
    async fn settle(
        &self,
        call: &ModelCall,
        charged: i64,
        usage: Option<Usage>,
        settled_at: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// What each call for this question was charged since `since`, `None` when not settled yet. In every
    /// account of the person, like the limit of the day.
    async fn charged_for(
        &self,
        user_id: Uuid,
        answer_id: Uuid,
        since: Date,
    ) -> Result<Vec<Option<i64>>, UseCaseError>;

    /// Of one account in the month of `day`, with what is still reserved.
    async fn account_spend(&self, workspace_id: Uuid, day: Date) -> Result<i64, UseCaseError>;

    /// Of every account in the month of `day`, with what is still reserved.
    async fn total_spend(&self, day: Date) -> Result<i64, UseCaseError>;

    async fn is_warned(&self, month: Date) -> Result<bool, UseCaseError>;

    async fn store_warning(
        &self,
        month: Date,
        warned_at: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// Takes the login out of the calls of every account before `first_kept`. The amounts stay.
    async fn forget_logins(&self, first_kept: Date) -> Result<(), UseCaseError>;
}
