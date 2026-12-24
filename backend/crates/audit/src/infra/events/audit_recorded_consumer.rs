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
                    changes: entry.changes().clone(),
                    actor_id: entry.actor_id,
                    channel: entry.channel,
                    action: entry.action,
                    entity: entry.entity,
                    entity_id: entry.entity_id,
                    occurred_at: event.occurred_at,
                },
            )
            .await?;
        Ok(response.data.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared_kernel::{AuditAction, AuditChanges, outbox};

    #[sqlx::test(migrations = false)]
    async fn sensitive_values_never_reach_the_outbox_or_the_audit_records(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        crate::migrate(&pool).await.unwrap();
        let workspace_id = Uuid::now_v7();
        let writer = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web);
        let sensitive = [
            ("cpf", "529.982.247-25"),
            ("cnpj", "12ABC34501DE35"),
            ("bank_account", "9876543-2"),
            ("bank_branch", "4321-X"),
            ("pix_key", "corretora@example.com"),
        ];
        let changes = sensitive
            .iter()
            .fold(AuditChanges::new(), |changes, (field, value)| {
                changes.masked(field, value)
            })
            .changed("address")
            .value("professional_name", "Corretora Exemplo");
        let event = AuditEntry::new(
            &writer,
            AuditAction::Updated,
            "profile",
            Uuid::now_v7(),
            changes,
        )
        .into_event(workspace_id)
        .unwrap();
        let mut tx = pool.begin().await.unwrap();
        outbox::publish(&mut tx, &event).await.unwrap();
        tx.commit().await.unwrap();

        AuditRecordedConsumer::new(pool.clone())
            .handle(&event)
            .await
            .unwrap();

        let in_outbox: String = sqlx::query_scalar("SELECT payload::text FROM kernel.outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        let in_audit: String = sqlx::query_scalar("SELECT changes::text FROM audit.records")
            .fetch_one(&pool)
            .await
            .unwrap();
        for stored in [in_outbox, in_audit] {
            for (field, value) in sensitive {
                assert!(stored.contains(field), "{field} missing");
                assert!(!stored.contains(value), "{field} leaked: {stored}");
            }
            assert!(stored.contains("•••.•••.•••-25"));
            assert!(stored.contains(r#""address": {"changed": true}"#));
            assert!(stored.contains("Corretora Exemplo"));
        }
    }
}
