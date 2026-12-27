use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::LeadForm;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedLeadForm {
    pub form: LeadForm,
    pub has_old_code: bool,
}

/// The one of the site that we host is only in the methods that name it.
#[async_trait]
pub trait LeadFormRepository: Send + Sync {
    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<LeadForm>, UseCaseError>;

    async fn find_by_key(&self, key: Uuid) -> Result<Option<LeadForm>, UseCaseError>;

    async fn find_of_broker_site(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<LeadForm>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<ListedLeadForm>, u64), UseCaseError>;

    async fn insert(
        &self,
        scope: Scope,
        form: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Conflict when the account already has one.
    async fn insert_of_broker_site(
        &self,
        scope: Scope,
        form: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        before: &LeadForm,
        after: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
