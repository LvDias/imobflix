use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{OffsetDateTime, Time};
use uuid::Uuid;

/// What one account has today in the name of the person. Only the hours: no name can reach the e-mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountDay {
    pub workspace_id: Uuid,
    pub name: String,
    pub visits: Vec<Option<Time>>,
    pub follow_ups: Vec<Option<Time>>,
}

#[async_trait]
pub trait DayAgenda: Send + Sync {
    /// Of each account where the person is now, as they see it now, with the hours in order.
    async fn of(&self, user_id: Uuid, now: OffsetDateTime)
    -> Result<Vec<AccountDay>, UseCaseError>;
}
