use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::index_of;
use crate::application::audit::checklist_item_event;
use crate::application::repositories::traits::ChecklistRepository;
use crate::enterprise::entities::ChecklistItem;

pub struct UpdateChecklistItemRequest {
    pub deal_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub text: Option<String>,
    pub done: Option<bool>,
    pub position: Option<u32>,
}

pub struct UpdateChecklistItemResponse {
    pub data: ChecklistItem,
}

pub struct UpdateChecklistItemUseCase {
    checklist_repository: Arc<dyn ChecklistRepository>,
}

impl UpdateChecklistItemUseCase {
    pub fn new(checklist_repository: Arc<dyn ChecklistRepository>) -> Self {
        Self {
            checklist_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateChecklistItemRequest,
    ) -> Result<UpdateChecklistItemResponse, UseCaseError> {
        actor.require("customer:write")?;

        let index = index_of(request.position)?;
        let items = self
            .checklist_repository
            .list(actor.into(), request.deal_id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        let (current, before) = items
            .iter()
            .enumerate()
            .find(|(_, item)| item.id() == request.id)
            .ok_or(UseCaseError::NotFound("checklist item"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("checklist item".into()));
        }
        let after = before.updated(request.text, request.done)?;
        let moved = index.is_some_and(|index| index.min(items.len() - 1) != current);
        if moved || after != *before {
            let action = AuditAction::Updated;
            let audit = checklist_item_event(actor, action, Some(before), &after, moved)?;
            self.checklist_repository
                .update(actor.into(), before, &after, index, audit)
                .await?;
        }

        Ok(UpdateChecklistItemResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryChecklistRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn an_item_is_edited_ticked_and_moved_with_its_version() {
        let [workspace_id, deal_id] = [Uuid::now_v7(), Uuid::now_v7()];
        let items = ["A", "B", "C"].map(|text| {
            ChecklistItem::new(workspace_id, deal_id, text.into(), false)
                .ok()
                .unwrap()
        });
        let repository = InMemoryChecklistRepository::new(workspace_id, deal_id, &items);
        let repository = Arc::new(repository);
        let use_case = UpdateChecklistItemUseCase::new(repository.clone());
        let request = |version| UpdateChecklistItemRequest {
            deal_id,
            id: items[0].id(),
            version,
            text: None,
            done: None,
            position: None,
        };
        let update = async |who: &Actor, request| {
            use_case
                .handle(who, request)
                .await
                .map(|response| response.data.version())
                .map_err(|error| error.status().as_u16())
        };
        let writer = actor(workspace_id, &["customer:write"]);

        let same = UpdateChecklistItemRequest {
            text: Some("A".into()),
            position: Some(1),
            ..request(1)
        };
        assert_eq!(update(&writer, same).await, Ok(1));
        assert!(repository.audits().is_empty());
        let moved = UpdateChecklistItemRequest {
            position: Some(2),
            ..request(1)
        };
        assert_eq!(update(&writer, moved).await, Ok(1));
        assert_eq!(repository.texts(), ["B", "A", "C"]);
        let edited = UpdateChecklistItemRequest {
            text: Some("Segredo".into()),
            done: Some(true),
            position: Some(99),
            ..request(1)
        };
        assert_eq!(update(&writer, edited).await, Ok(2));
        assert_eq!(repository.texts(), ["B", "C", "Segredo"]);
        let changes: Vec<_> = repository
            .audits()
            .iter()
            .map(|audit| audit.payload["changes"].clone())
            .collect();
        let changed = json!({ "changed": true });
        assert_eq!(
            changes,
            [
                json!({ "deal_id": deal_id, "position": changed }),
                json!({ "deal_id": deal_id, "position": changed, "text": changed, "done": true }),
            ]
        );

        assert_eq!(update(&writer, request(1)).await, Err(409));
        let first = UpdateChecklistItemRequest {
            position: Some(0),
            ..request(2)
        };
        assert_eq!(update(&writer, first).await, Err(422));
        let unknown = UpdateChecklistItemRequest {
            id: Uuid::now_v7(),
            ..request(2)
        };
        assert_eq!(update(&writer, unknown).await, Err(404));
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(update(&stranger, request(2)).await, Err(404));
        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(update(&reader, request(2)).await, Err(403));
    }
}
