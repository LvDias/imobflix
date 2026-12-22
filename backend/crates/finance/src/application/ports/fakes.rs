use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{FinanceMember, FinanceMembers};

#[derive(Default)]
pub struct InMemoryFinanceMembers {
    by_workspace: Mutex<HashMap<Uuid, Vec<FinanceMember>>>,
}

impl InMemoryFinanceMembers {
    pub fn set(&self, workspace_id: Uuid, members: Vec<FinanceMember>) {
        self.by_workspace
            .lock()
            .unwrap()
            .insert(workspace_id, members);
    }
}

#[async_trait]
impl FinanceMembers for InMemoryFinanceMembers {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<FinanceMember>, UseCaseError> {
        Ok(self
            .by_workspace
            .lock()
            .unwrap()
            .get(&workspace_id)
            .cloned()
            .unwrap_or_default())
    }
}
