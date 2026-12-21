use std::sync::Arc;

use shared_kernel::{Actor, AuditEntry, Channel, OutboxEvent, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::audit_record::register::{
    REGISTER_PERMISSION, RegisterAuditRecordRequest, RegisterAuditRecordUseCase,
};
use crate::infra::database::PostgresAuditRecordRepository;

pub struct AuditRecordedConsumer {
    register: RegisterAuditRecordUseCase,
}

impl AuditRecordedConsumer {
    pub fn new(pool: PgPool) -> Self {
        Self {
            register: RegisterAuditRecordUseCase::new(Arc::new(
                PostgresAuditRecordRepository::new(pool),
            )),
        }
    }

    pub async fn handle(&self, event: &OutboxEvent) -> Result<Uuid, UseCaseError> {
        let entry = AuditEntry::from_event(event)?;
        let system = Actor::new(
            Uuid::nil(),
            event.workspace_id,
            vec![REGISTER_PERMISSION.to_string()],
            Channel::System,
        );
        let response = self
            .register
            .handle(
                &system,
                RegisterAuditRecordRequest {
                    event_id: event.id,
                    actor_id: entry.actor_id,
                    channel: entry.channel,
                    action: entry.action,
                    entity: entry.entity,
                    entity_id: entry.entity_id,
                    changes: entry.changes,
                    occurred_at: event.occurred_at,
                },
            )
            .await?;
        Ok(response.data.id())
    }
}
