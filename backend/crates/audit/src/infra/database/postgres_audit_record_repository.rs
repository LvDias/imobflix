use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::{Channel, FINANCE_ENTITY_PREFIX, PageRequest, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{AuditRecordFilter, AuditRecordRepository};
use crate::enterprise::entities::{AuditRecord, AuditRecordData};

pub struct PostgresAuditRecordRepository {
    pool: PgPool,
}

impl PostgresAuditRecordRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AuditRecordRow {
    id: Uuid,
    event_id: Uuid,
    workspace_id: Uuid,
    actor_id: Uuid,
    channel: String,
    action: String,
    entity: String,
    entity_id: Uuid,
    changes: Value,
    occurred_at: OffsetDateTime,
}

impl TryFrom<AuditRecordRow> for AuditRecord {
    type Error = UseCaseError;

    fn try_from(row: AuditRecordRow) -> Result<Self, Self::Error> {
        Ok(AuditRecord::restore(
            row.id,
            AuditRecordData {
                event_id: row.event_id,
                workspace_id: row.workspace_id,
                actor_id: row.actor_id,
                channel: Channel::parse(&row.channel)?,
                action: row.action,
                entity: row.entity,
                entity_id: row.entity_id,
                changes: row.changes,
                occurred_at: row.occurred_at,
            },
        ))
    }
}

#[async_trait]
impl AuditRecordRepository for PostgresAuditRecordRepository {
    async fn insert(&self, record: &AuditRecord) -> Result<AuditRecord, UseCaseError> {
        sqlx::query(
            "INSERT INTO audit.records (id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (event_id) DO NOTHING",
        )
        .bind(record.id())
        .bind(record.event_id())
        .bind(record.workspace_id())
        .bind(record.actor_id())
        .bind(record.channel().as_str())
        .bind(record.action())
        .bind(record.entity())
        .bind(record.entity_id())
        .bind(record.changes())
        .bind(record.occurred_at())
        .execute(&self.pool)
        .await?;

        let row = sqlx::query_as::<_, AuditRecordRow>(
            "SELECT id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at \
             FROM audit.records WHERE workspace_id = $1 AND event_id = $2",
        )
        .bind(record.workspace_id())
        .bind(record.event_id())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| UseCaseError::Conflict("event_id already used by another workspace".into()))?;
        row.try_into()
    }

    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AuditRecord>, UseCaseError> {
        sqlx::query_as::<_, AuditRecordRow>(
            "SELECT id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at \
             FROM audit.records WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        filter: &AuditRecordFilter,
        includes_finance: bool,
        page: PageRequest,
    ) -> Result<(Vec<AuditRecord>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit.records WHERE workspace_id = $1 \
             AND ($2::text IS NULL OR entity = $2) AND ($3::uuid IS NULL OR entity_id = $3) \
             AND ($4 OR NOT starts_with(entity, $5))",
        )
        .bind(workspace_id)
        .bind(&filter.entity)
        .bind(filter.entity_id)
        .bind(includes_finance)
        .bind(FINANCE_ENTITY_PREFIX)
        .fetch_one(&self.pool)
        .await?;

        let rows = sqlx::query_as::<_, AuditRecordRow>(
            "SELECT id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at \
             FROM audit.records WHERE workspace_id = $1 \
             AND ($2::text IS NULL OR entity = $2) AND ($3::uuid IS NULL OR entity_id = $3) \
             AND ($4 OR NOT starts_with(entity, $5)) \
             ORDER BY occurred_at DESC, id DESC LIMIT $6 OFFSET $7",
        )
        .bind(workspace_id)
        .bind(&filter.entity)
        .bind(filter.entity_id)
        .bind(includes_finance)
        .bind(FINANCE_ENTITY_PREFIX)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;

        let records = rows
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()?;
        Ok((records, u64::try_from(total).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::application::usecases::audit_record::get::{
        GetAuditRecordRequest, GetAuditRecordUseCase,
    };
    use crate::application::usecases::audit_record::list::{
        ListAuditRecordsRequest, ListAuditRecordsUseCase,
    };
    use crate::application::usecases::audit_record::test_support::{data, finance_reader, reader};
    use shared_kernel::clock;
    use time::Duration;

    #[sqlx::test(migrations = "./migrations")]
    async fn workspace_cannot_get_or_list_another_workspace_records(pool: PgPool) {
        let repository = Arc::new(PostgresAuditRecordRepository::new(pool));
        let workspace_a = Uuid::now_v7();
        let workspace_b = Uuid::now_v7();
        let record_a = AuditRecord::new(data(workspace_a, "property", clock::now())).unwrap();
        let record_b = AuditRecord::new(data(workspace_b, "property", clock::now())).unwrap();
        repository.insert(&record_a).await.unwrap();
        repository.insert(&record_b).await.unwrap();
        let get = GetAuditRecordUseCase::new(repository.clone());
        let list = ListAuditRecordsUseCase::new(repository);

        let error = get
            .handle(
                &reader(workspace_b),
                GetAuditRecordRequest { id: record_a.id() },
            )
            .await
            .err()
            .unwrap();
        let listed = list
            .handle(
                &reader(workspace_b),
                ListAuditRecordsRequest {
                    filter: AuditRecordFilter::default(),
                    page: PageRequest::default(),
                },
            )
            .await
            .unwrap();

        assert_eq!(error.status().as_u16(), 404);
        assert_eq!(listed.data, vec![record_b]);
        assert_eq!(listed.meta.total, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn insert_is_idempotent_per_event_and_list_orders_newest_first(pool: PgPool) {
        let repository = PostgresAuditRecordRepository::new(pool);
        let workspace_id = Uuid::now_v7();
        let now = clock::now();
        let older =
            AuditRecord::new(data(workspace_id, "property", now - Duration::minutes(1))).unwrap();
        let newer = AuditRecord::new(data(workspace_id, "customer", now)).unwrap();
        repository.insert(&older).await.unwrap();
        repository.insert(&newer).await.unwrap();
        let duplicate = AuditRecord::new(data(workspace_id, "property", now)).unwrap();
        let duplicate = AuditRecord::restore(
            duplicate.id(),
            AuditRecordData {
                event_id: older.event_id(),
                ..data(workspace_id, "property", now)
            },
        );

        let stored = repository.insert(&duplicate).await.unwrap();
        let (all, total) = repository
            .list(
                workspace_id,
                &AuditRecordFilter::default(),
                false,
                PageRequest::default(),
            )
            .await
            .unwrap();
        let (filtered, _) = repository
            .list(
                workspace_id,
                &AuditRecordFilter {
                    entity: Some("property".into()),
                    entity_id: Some(older.entity_id()),
                },
                false,
                PageRequest::default(),
            )
            .await
            .unwrap();

        assert_eq!(stored.id(), older.id());
        assert_eq!(total, 2);
        assert_eq!(
            all.iter().map(AuditRecord::id).collect::<Vec<_>>(),
            vec![newer.id(), older.id()]
        );
        assert_eq!(filtered.len(), 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn finance_records_are_listed_only_with_finance_manage(pool: PgPool) {
        let repository = Arc::new(PostgresAuditRecordRepository::new(pool));
        let workspace_id = Uuid::now_v7();
        let now = clock::now();
        for (minutes, entity) in ["financing", "finance.entry", "property"]
            .into_iter()
            .enumerate()
        {
            let at = now - Duration::minutes(minutes as i64);
            let record = AuditRecord::new(data(workspace_id, entity, at)).unwrap();
            repository.insert(&record).await.unwrap();
        }
        let list = ListAuditRecordsUseCase::new(repository);

        for (actor, entity, expected) in [
            (reader(workspace_id), None, vec!["financing", "property"]),
            (reader(workspace_id), Some("finance.entry"), vec![]),
            (
                finance_reader(workspace_id),
                None,
                vec!["financing", "finance.entry", "property"],
            ),
            (finance_reader(Uuid::now_v7()), None, vec![]),
        ] {
            let response = list
                .handle(
                    &actor,
                    ListAuditRecordsRequest {
                        filter: AuditRecordFilter {
                            entity: entity.map(str::to_string),
                            entity_id: None,
                        },
                        page: PageRequest::default(),
                    },
                )
                .await
                .unwrap();
            let entities: Vec<&str> = response.data.iter().map(AuditRecord::entity).collect();
            assert_eq!(entities, expected);
            assert_eq!(response.meta.total, expected.len() as u64);
        }
    }
}
