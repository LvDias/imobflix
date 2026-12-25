use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::{PropertyDesk, WRITE};
use crate::application::repositories::traits::RemovedProperty;
use crate::application::scope::Scope;

pub struct ListRemovedPropertiesRequest {
    pub page: PageRequest,
}

pub struct ListRemovedPropertiesResponse {
    pub data: Vec<(RemovedProperty, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListRemovedPropertiesUseCase {
    desk: PropertyDesk,
}

impl ListRemovedPropertiesUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRemovedPropertiesRequest,
    ) -> Result<ListRemovedPropertiesResponse, UseCaseError> {
        actor.require(WRITE)?;

        let workspace_id = actor.workspace_id();
        let member_id = self.desk.member_id(actor).await?;
        let removable = Scope::from(actor).removable(member_id);
        let (removed, total) = self
            .desk
            .property_repository
            .list_removed(removable, request.page)
            .await?;
        let names = self.desk.names(workspace_id).await?;
        let named = |property: RemovedProperty| {
            let name = names.get(&property.removed_by_member_id).cloned();
            (property, name)
        };
        Ok(ListRemovedPropertiesResponse {
            data: removed.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
