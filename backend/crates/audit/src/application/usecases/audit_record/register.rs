use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, Channel, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::AuditRecordRepository;
use crate::enterprise::entities::{AuditRecord, AuditRecordData};

pub const REGISTER_PERMISSION: &str = "audit:register";

pub struct RegisterAuditRecordRequest {
    pub event_id: Uuid,
    pub actor_id: Uuid,
    pub channel: Channel,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    pub changes: Value,
    pub occurred_at: OffsetDateTime,
}

pub struct RegisterAuditRecordResponse {
    pub data: AuditRecord,
}

pub struct RegisterAuditRecordUseCase {
    audit_record_repository: Arc<dyn AuditRecordRepository>,
}

impl RegisterAuditRecordUseCase {
    pub fn new(audit_record_repository: Arc<dyn AuditRecordRepository>) -> Self {
        Self {
            audit_record_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAuditRecordRequest,
    ) -> Result<RegisterAuditRecordResponse, UseCaseError> {
        actor.require(REGISTER_PERMISSION)?;

        let record = AuditRecord::new(AuditRecordData {
            event_id: request.event_id,
            workspace_id: actor.workspace_id(),
            actor_id: request.actor_id,
            channel: request.channel,
            action: request.action,
            entity: request.entity,
            entity_id: request.entity_id,
            changes: request.changes,
            occurred_at: request.occurred_at,
        })?;

        let data = self.audit_record_repository.insert(&record).await?;

        Ok(RegisterAuditRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryAuditRecordRepository;
    use crate::application::repositories::traits::AuditRecordFilter;
    use shared_kernel::{PageRequest, clock};

    fn system(workspace_id: Uuid) -> Actor {
        Actor::new(
            Uuid::nil(),
            workspace_id,
            vec![REGISTER_PERMISSION.into()],
            Channel::System,
        )
    }

    fn request(event_id: Uuid) -> RegisterAuditRecordRequest {
        RegisterAuditRecordRequest {
            event_id,
            actor_id: Uuid::now_v7(),
            channel: Channel::Web,
            action: "created".into(),
            entity: "property".into(),
            entity_id: Uuid::now_v7(),
            changes: serde_json::json!({}),
            occurred_at: clock::now(),
        }
    }

    #[tokio::test]
    async fn registers_in_the_actor_workspace_once_per_event() {
        let repository = Arc::new(InMemoryAuditRecordRepository::default());
        let use_case = RegisterAuditRecordUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();

        let first = use_case
            .handle(&system(workspace_id), request(event_id))
            .await
            .unwrap();
        let second = use_case
            .handle(&system(workspace_id), request(event_id))
            .await
            .unwrap();

        assert_eq!(first.data.workspace_id(), workspace_id);
        assert_eq!(second.data.id(), first.data.id());
        let (_, total) = repository
            .list(
                workspace_id,
                &AuditRecordFilter::default(),
                false,
                PageRequest::default(),
            )
            .await
            .unwrap();
        assert_eq!(total, 1);
    }

    #[tokio::test]
    async fn rejects_actor_without_permission_with_403() {
        let use_case =
            RegisterAuditRecordUseCase::new(Arc::new(InMemoryAuditRecordRepository::default()));
        let actor = Actor::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            vec!["audit:read".into()],
            Channel::Web,
        );

        let error = use_case
            .handle(&actor, request(Uuid::now_v7()))
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
    }

    #[tokio::test]
    async fn rejects_blank_action_with_422() {
        let use_case =
            RegisterAuditRecordUseCase::new(Arc::new(InMemoryAuditRecordRepository::default()));
        let mut invalid = request(Uuid::now_v7());
        invalid.action = String::new();

        let error = use_case
            .handle(&system(Uuid::now_v7()), invalid)
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 422);
    }
}
