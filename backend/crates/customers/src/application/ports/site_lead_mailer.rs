use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

/// Says only that somebody asked for contact: never who, from where or how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteLeadEmail {
    pub workspace_id: Uuid,
    /// The same when it is tried again, until another lead arrives.
    pub waiting_since: OffsetDateTime,
}

#[async_trait]
pub trait SiteLeadMailer: Send + Sync {
    /// To the login of the owner of the account. NotFound: nobody is to be told, because the site or the switch is
    /// off, or the account is suspended or closed.
    async fn send(&self, email: &SiteLeadEmail) -> Result<(), UseCaseError>;
}
