use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::checklist_item_event;
use crate::application::repositories::traits::ChecklistRepository;
use crate::enterprise::entities::ChecklistItem;

pub struct RemoveChecklistItemRequest {
    pub deal_id: Uuid,
    pub id: Uuid,
}

pub struct RemoveChecklistItemResponse {
    pub data: ChecklistItem,
}

pub struct RemoveChecklistItemUseCase {
    checklist_repository: Arc<dyn ChecklistRepository>,
}

impl RemoveChecklistItemUseCase {
    pub fn new(checklist_repository: Arc<dyn ChecklistRepository>) -> Self {
        Self {
            checklist_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveChecklistItemRequest,
    ) -> Result<RemoveChecklistItemResponse, UseCaseError> {
        actor.require("customer:write")?;

        let item = self
            .checklist_repository
            .list(actor.into(), request.deal_id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?
            .into_iter()
            .find(|item| item.id() == request.id)
            .ok_or(UseCaseError::NotFound("checklist item"))?;
        let audit = checklist_item_event(actor, AuditAction::Deleted, Some(&item), &item, false)?;
        self.checklist_repository
            .remove(actor.into(), &item, audit)
            .await?;

        Ok(RemoveChecklistItemResponse { data: item })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryChecklistRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn an_item_leaves_once_and_only_by_who_writes_in_the_workspace() {
        let [workspace_id, deal_id] = [Uuid::now_v7(), Uuid::now_v7()];
        let item = ChecklistItem::new(workspace_id, deal_id, "Matrícula".into(), true)
            .ok()
            .unwrap();
        let id = item.id();
        let repository = InMemoryChecklistRepository::new(workspace_id, deal_id, &[item]);
        let repository = Arc::new(repository);
        let use_case = RemoveChecklistItemUseCase::new(repository.clone());
        let remove = async |who: &Actor| {
            use_case
                .handle(who, RemoveChecklistItemRequest { deal_id, id })
                .await
                .map(|response| response.data.done())
                .map_err(|error| error.status().as_u16())
        };

        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(remove(&reader).await, Err(403));
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(remove(&stranger).await, Err(404));
        let writer = actor(workspace_id, &["customer:write"]);
        assert_eq!(remove(&writer).await, Ok(true));
        assert_eq!(remove(&writer).await, Err(404));
        assert_eq!(repository.audits().len(), 1);
    }
}
