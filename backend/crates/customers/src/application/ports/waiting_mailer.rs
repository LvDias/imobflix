use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

/// Says how many customers wait and until when: never the name of one, nor of the agency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingEmail {
    pub id: Uuid,
    pub user_id: Uuid,
    pub customers: usize,
    pub last_day: Date,
}

#[async_trait]
pub trait WaitingMailer: Send + Sync {
    /// On the day of the departure. It never speaks of a term.
    async fn tell_who_left(
        &self,
        id: Uuid,
        user_id: Uuid,
        customers: i64,
    ) -> Result<(), UseCaseError>;
    /// The address is read now, not at the departure.
    async fn send(&self, email: &WaitingEmail) -> Result<(), UseCaseError>;
    /// Tells the operation how many people were not reached today.
    async fn alert(&self, people: i64) -> Result<(), UseCaseError>;
}
