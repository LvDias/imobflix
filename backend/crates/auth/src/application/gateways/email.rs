use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct EmailMessage {
    pub id: Uuid,
    pub to: String,
    pub subject: String,
    pub text: String,
}

#[async_trait]
pub trait EmailGateway: Send + Sync {
    async fn send(&self, message: &EmailMessage) -> Result<(), UseCaseError>;
}
