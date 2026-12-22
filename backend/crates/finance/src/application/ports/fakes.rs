use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{ChargeMailer, ChargeNoticeEmail, FinanceMember, FinanceMembers};

#[derive(Default)]
pub struct InMemoryChargeMailer {
    sent: Mutex<Vec<ChargeNoticeEmail>>,
    refused: Mutex<Vec<Uuid>>,
}

impl InMemoryChargeMailer {
    pub fn sent(&self) -> Vec<ChargeNoticeEmail> {
        self.sent.lock().unwrap().clone()
    }

    pub fn refuse(&self, user_ids: Vec<Uuid>) {
        *self.refused.lock().unwrap() = user_ids;
    }
}

#[async_trait]
impl ChargeMailer for InMemoryChargeMailer {
    async fn send(&self, email: &ChargeNoticeEmail) -> Result<(), UseCaseError> {
        if self.refused.lock().unwrap().contains(&email.user_id) {
            return Err(UseCaseError::ExternalService("email_refused".into()));
        }
        self.sent.lock().unwrap().push(email.clone());
        Ok(())
    }
}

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
