use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::index_of;
use crate::application::audit::checklist_item_event;
use crate::application::repositories::traits::ChecklistRepository;
use crate::enterprise::entities::ChecklistItem;

pub struct RegisterChecklistItemRequest {
    pub deal_id: Uuid,
    pub text: String,
    pub done: bool,
    pub position: Option<u32>,
}

pub struct RegisterChecklistItemResponse {
    pub data: ChecklistItem,
}

pub struct RegisterChecklistItemUseCase {
    checklist_repository: Arc<dyn ChecklistRepository>,
}

impl RegisterChecklistItemUseCase {
    pub fn new(checklist_repository: Arc<dyn ChecklistRepository>) -> Self {
        Self {
            checklist_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterChecklistItemRequest,
    ) -> Result<RegisterChecklistItemResponse, UseCaseError> {
        actor.require("customer:write")?;

        let index = index_of(request.position)?;
        let item = ChecklistItem::new(
            actor.workspace_id(),
            request.deal_id,
            request.text,
            request.done,
        )?;
        let audit = checklist_item_event(actor, AuditAction::Created, None, &item, false)?;
        self.checklist_repository
            .register(actor.into(), &item, index, audit)
            .await?;

        Ok(RegisterChecklistItemResponse { data: item })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryChecklistRepository;
    use crate::enterprise::entities::MAX_CHECKLIST_ITEMS;
    use crate::test_support::actor;

    #[tokio::test]
    async fn an_item_enters_at_the_end_or_in_its_place_up_to_50() {
        let [workspace_id, deal_id] = [Uuid::now_v7(), Uuid::now_v7()];
        let repository = Arc::new(InMemoryChecklistRepository::new(workspace_id, deal_id, &[]));
        let use_case = RegisterChecklistItemUseCase::new(repository.clone());
        let register = async |who: &Actor, text: &str, position| {
            let request = RegisterChecklistItemRequest {
                deal_id,
                text: text.into(),
                done: false,
                position,
            };
            use_case
                .handle(who, request)
                .await
                .map(|_| ())
                .map_err(|error| (error.status().as_u16(), error.body().error.field))
        };
        let on = |field: &str| Err((422, Some(field.to_string())));
        let writer = actor(workspace_id, &["customer:write"]);

        assert_eq!(register(&writer, "Reservado", None).await, Ok(()));
        assert_eq!(register(&writer, "Último", Some(9)).await, Ok(()));
        assert_eq!(register(&writer, "Primeiro", Some(1)).await, Ok(()));
        assert_eq!(repository.texts(), ["Primeiro", "Reservado", "Último"]);
        let audit = &repository.audits()[0].payload;
        assert_eq!(
            audit["changes"],
            json!({ "deal_id": deal_id, "text": { "changed": true }, "done": false })
        );

        assert_eq!(register(&writer, " ", None).await, on("text"));
        assert_eq!(register(&writer, "Item", Some(0)).await, on("position"));
        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(register(&reader, "Item", None).await, Err((403, None)));
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(register(&stranger, "Item", None).await, Err((404, None)));
        for _ in 3..MAX_CHECKLIST_ITEMS {
            assert_eq!(register(&writer, "Item", None).await, Ok(()));
        }
        assert_eq!(register(&writer, "Item", None).await, on("text"));
        assert_eq!(repository.audits().len(), MAX_CHECKLIST_ITEMS);
    }
}
