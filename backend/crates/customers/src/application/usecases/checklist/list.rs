use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ChecklistRepository;
use crate::enterprise::entities::ChecklistItem;

pub struct ListChecklistItemsRequest {
    pub deal_id: Uuid,
}

pub struct ListChecklistItemsResponse {
    pub data: Vec<ChecklistItem>,
}

pub struct ListChecklistItemsUseCase {
    checklist_repository: Arc<dyn ChecklistRepository>,
}

impl ListChecklistItemsUseCase {
    pub fn new(checklist_repository: Arc<dyn ChecklistRepository>) -> Self {
        Self {
            checklist_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListChecklistItemsRequest,
    ) -> Result<ListChecklistItemsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let data = self
            .checklist_repository
            .list(actor.workspace_id(), request.deal_id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;

        Ok(ListChecklistItemsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryChecklistRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn only_who_reads_customers_of_the_workspace_sees_the_items() {
        let [workspace_id, deal_id] = [Uuid::now_v7(), Uuid::now_v7()];
        let item = ChecklistItem::new(workspace_id, deal_id, "Matrícula".into(), false)
            .ok()
            .unwrap();
        let repository = InMemoryChecklistRepository::new(workspace_id, deal_id, &[item]);
        let use_case = ListChecklistItemsUseCase::new(Arc::new(repository));
        let list = async |who: &Actor| {
            use_case
                .handle(who, ListChecklistItemsRequest { deal_id })
                .await
                .map(|response| response.data.len())
                .map_err(|error| error.status().as_u16())
        };

        assert_eq!(list(&actor(workspace_id, &["customer:read"])).await, Ok(1));
        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        assert_eq!(list(&stranger).await, Err(404));
        let finance = actor(workspace_id, &["finance:access"]);
        assert_eq!(list(&finance).await, Err(403));
    }
}
