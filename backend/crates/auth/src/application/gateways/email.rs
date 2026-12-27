use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// The mail service takes nothing more for now: another attempt soon only fails again.
pub const EMAIL_QUOTA_OVER: &str = "email_quota_over";

#[derive(Clone, PartialEq, Eq)]
pub struct EmailMessage {
    pub id: Uuid,
    /// An answer goes to the support, with the text of the e-mail in it: never one with a code or a link that only the
    /// person may use, nor an alert to the operation.
    pub takes_replies: bool,
    pub to: String,
    pub subject: String,
    pub text: String,
}

#[async_trait]
pub trait EmailGateway: Send + Sync {
    async fn send(&self, message: &EmailMessage) -> Result<(), UseCaseError>;
}
