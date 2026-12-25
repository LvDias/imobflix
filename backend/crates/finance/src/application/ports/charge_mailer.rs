use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct ChargeNoticeLine {
    pub name: String,
    pub due_date: Date,
    pub is_late: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ChargeNoticeEmail {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub charges: Vec<ChargeNoticeLine>,
}

#[async_trait]
pub trait ChargeMailer: Send + Sync {
    /// NotFound: the person or the account no longer exists.
    async fn send(&self, email: &ChargeNoticeEmail) -> Result<(), UseCaseError>;
}
