use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::AuthorizationDesk;
use crate::application::repositories::traits::AuthorizationChange;
use crate::application::usecases::property::require_documents;

pub struct ListAuthorizationChangesRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub page: PageRequest,
}

pub struct ListAuthorizationChangesResponse {
    /// Without a name when the person left the account.
    pub data: Vec<(AuthorizationChange, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListAuthorizationChangesUseCase {
    desk: AuthorizationDesk,
}

impl ListAuthorizationChangesUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAuthorizationChangesRequest,
    ) -> Result<ListAuthorizationChangesResponse, UseCaseError> {
        require_documents(actor)?;

        let workspace_id = actor.workspace_id();
        self.desk
            .view(actor, request.property_id, request.id)
            .await?;
        let (changes, total) = self
            .desk
            .authorization_repository
            .list_changes(workspace_id, request.id, request.page)
            .await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |change: AuthorizationChange| {
            let name = change.member_id.and_then(|id| names.get(&id).cloned());
            (change, name)
        };
        Ok(ListAuthorizationChangesResponse {
            data: changes.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
