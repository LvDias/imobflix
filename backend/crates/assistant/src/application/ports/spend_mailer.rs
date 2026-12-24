use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[async_trait]
pub trait SpendMailer: Send + Sync {
    /// The same `id` is the same e-mail, sent again after a failure.
    async fn warn(&self, id: Uuid) -> Result<(), UseCaseError>;
}
