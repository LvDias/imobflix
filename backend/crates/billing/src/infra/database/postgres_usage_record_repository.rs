use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{UsageRecordRepository, UsageTotals};
use crate::enterprise::entities::{UsageRecord, UsageRecordData};
use crate::enterprise::value_objects::{UsageMetric, UsagePeriod};

pub struct PostgresUsageRecordRepository {
    pool: PgPool,
}

impl PostgresUsageRecordRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct UsageRecordRow {
    id: Uuid,
    event_id: Uuid,
    workspace_id: Uuid,
    metric: String,
    occurred_at: OffsetDateTime,
}

impl TryFrom<UsageRecordRow> for UsageRecord {
    type Error = UseCaseError;

    fn try_from(row: UsageRecordRow) -> Result<Self, Self::Error> {
        Ok(UsageRecord::restore(
            row.id,
            UsageRecordData {
                event_id: row.event_id,
                workspace_id: row.workspace_id,
                metric: UsageMetric::parse(&row.metric)?,
                occurred_at: row.occurred_at,
            },
        ))
    }
}

#[async_trait]
impl UsageRecordRepository for PostgresUsageRecordRepository {
    async fn insert(&self, record: &UsageRecord) -> Result<UsageRecord, UseCaseError> {
        sqlx::query(
            "INSERT INTO billing.usage_records (id, event_id, workspace_id, metric, period_start, occurred_at) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (event_id) DO NOTHING",
        )
        .bind(record.id())
        .bind(record.event_id())
        .bind(record.workspace_id())
        .bind(record.metric().as_str())
        .bind(record.period().start())
        .bind(record.occurred_at())
        .execute(&self.pool)
        .await?;

        sqlx::query_as::<_, UsageRecordRow>(
            "SELECT id, event_id, workspace_id, metric, occurred_at \
             FROM billing.usage_records WHERE workspace_id = $1 AND event_id = $2",
        )
        .bind(record.workspace_id())
        .bind(record.event_id())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| UseCaseError::Conflict("event_id already used by another workspace".into()))?
        .try_into()
    }

    async fn totals(
        &self,
        workspace_id: Uuid,
        period: UsagePeriod,
    ) -> Result<UsageTotals, UseCaseError> {
        let (published_properties, received_leads) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE metric = $3), count(*) FILTER (WHERE metric = $4) \
             FROM billing.usage_records WHERE workspace_id = $1 AND period_start = $2",
        )
        .bind(workspace_id)
        .bind(period.start())
        .bind(UsageMetric::PublishedProperties.as_str())
        .bind(UsageMetric::ReceivedLeads.as_str())
        .fetch_one(&self.pool)
        .await?;
        Ok(UsageTotals {
            published_properties,
            received_leads,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::format_description::well_known::Rfc3339;

    use super::*;

    fn record(workspace_id: Uuid, metric: UsageMetric, occurred_at: &str) -> UsageRecord {
        UsageRecord::new(UsageRecordData {
            event_id: Uuid::now_v7(),
            workspace_id,
            metric,
            occurred_at: OffsetDateTime::parse(occurred_at, &Rfc3339).unwrap(),
        })
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn counts_each_event_once_in_its_sao_paulo_month(pool: PgPool) {
        let repository = PostgresUsageRecordRepository::new(pool);
        let workspace_id = Uuid::now_v7();
        let november = record(
            workspace_id,
            UsageMetric::PublishedProperties,
            "2026-12-01T02:59:59Z",
        );
        let december = record(
            workspace_id,
            UsageMetric::PublishedProperties,
            "2026-12-01T03:00:00Z",
        );
        let lead = record(
            workspace_id,
            UsageMetric::ReceivedLeads,
            "2027-01-01T02:59:59Z",
        );
        for usage in [&november, &december, &lead] {
            repository.insert(usage).await.unwrap();
        }
        let redelivered = UsageRecord::new(UsageRecordData {
            event_id: december.event_id(),
            workspace_id,
            metric: december.metric(),
            occurred_at: december.occurred_at(),
        });

        assert_eq!(repository.insert(&redelivered).await.unwrap(), december);
        assert_eq!(
            repository
                .totals(workspace_id, november.period())
                .await
                .unwrap(),
            UsageTotals {
                published_properties: 1,
                received_leads: 0
            }
        );
        assert_eq!(
            repository
                .totals(workspace_id, december.period())
                .await
                .unwrap(),
            UsageTotals {
                published_properties: 1,
                received_leads: 1
            }
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn workspace_cannot_read_or_take_over_another_workspace_usage(pool: PgPool) {
        let repository = PostgresUsageRecordRepository::new(pool);
        let workspace_a = Uuid::now_v7();
        let workspace_b = Uuid::now_v7();
        let usage_a = record(
            workspace_a,
            UsageMetric::ReceivedLeads,
            "2026-12-10T12:00:00Z",
        );
        repository.insert(&usage_a).await.unwrap();
        let same_event = UsageRecord::new(UsageRecordData {
            event_id: usage_a.event_id(),
            workspace_id: workspace_b,
            metric: usage_a.metric(),
            occurred_at: usage_a.occurred_at(),
        });

        let error = repository.insert(&same_event).await.unwrap_err();

        assert_eq!(error.status().as_u16(), 409);
        let leads = |workspace_id| repository.totals(workspace_id, usage_a.period());
        assert_eq!(leads(workspace_a).await.unwrap().received_leads, 1);
        assert_eq!(leads(workspace_b).await.unwrap().received_leads, 0);
    }
}
