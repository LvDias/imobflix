use async_trait::async_trait;
use shared_kernel::{Actor, SignedInUser, UseCaseError};
use uuid::Uuid;

/// Who asked, read again each time: the session, the active account or the role may have ended.
#[async_trait]
pub trait ChatSession: Send + Sync {
    async fn actor(&self) -> Result<Actor, UseCaseError>;
}

pub trait ChatSessions: Send + Sync {
    fn open(&self, user: SignedInUser, workspace_id: Uuid) -> Box<dyn ChatSession>;
}
