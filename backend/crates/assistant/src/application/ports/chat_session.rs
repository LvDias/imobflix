use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};

/// Who asked, read again each time: the session, the active account or the role may have ended.
#[async_trait]
pub trait ChatSession: Send + Sync {
    async fn actor(&self) -> Result<Actor, UseCaseError>;
}
