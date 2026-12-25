use std::fmt;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct FinanceMember {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub is_owner: bool,
    /// Closed their own account. Still listed, so that saving a book does not take it from them.
    pub is_person_removed: bool,
}

impl fmt::Debug for FinanceMember {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FinanceMember")
            .field("id", &self.id)
            .field("is_owner", &self.is_owner)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait FinanceMembers: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<FinanceMember>, UseCaseError>;
}
