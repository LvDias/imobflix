use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::activities::{self, ActivityRow, COLUMNS};
use super::contacts;
use super::targets::{self, LIVE};
use crate::application::repositories::traits::{ActivityRepository, TimelineFilter, TimelineItem};
use crate::enterprise::entities::{Activity, ActivityContent, ActivityTarget};
use crate::enterprise::value_objects::RecordKind;

pub struct PostgresActivityRepository {
    pool: PgPool,
}

impl PostgresActivityRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct TimelineRow {
    #[sqlx(flatten)]
    activity: ActivityRow,
    contact_name: Option<String>,
    property_title: Option<String>,
}

fn record_kinds() -> Vec<&'static str> {
    RecordKind::ALL.iter().map(|kind| kind.as_str()).collect()
}

#[async_trait]
impl ActivityRepository for PostgresActivityRepository {
    async fn find_record(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Activity>, UseCaseError> {
        sqlx::query_as::<_, ActivityRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM customers.activities t \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND kind = ANY ($3) AND {LIVE}"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(record_kinds())
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn timeline(
        &self,
        workspace_id: Uuid,
        target: ActivityTarget,
        filter: Option<TimelineFilter>,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError> {
        let (table, entity, about, id) = match target {
            ActivityTarget::Contact(id) => (
                "contacts",
                "contact",
                "(contact_id = $2 OR deal_id = ANY (ARRAY(SELECT p.deal_id FROM customers.deal_parties p \
                 WHERE p.workspace_id = $1 AND p.contact_id = $2)))",
                id,
            ),
            ActivityTarget::Deal(id) => ("deals", "deal", "deal_id = $2", id),
        };
        let mut conn = self.pool.acquire().await?;
        let exists: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM customers.{table} \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL)"
        )))
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        if !exists {
            return Err(UseCaseError::NotFound(entity));
        }

        let matching = format!(
            "FROM customers.activities t WHERE workspace_id = $1 AND deleted_at IS NULL AND {about} \
             AND ($3::boolean IS NULL OR (kind = ANY ($4)) = $3) AND {LIVE}"
        );
        let only_records = filter.map(|filter| filter == TimelineFilter::Records);
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {matching}")))
                .bind(workspace_id)
                .bind(id)
                .bind(only_records)
                .bind(record_kinds())
                .fetch_one(&mut *conn)
                .await?;
        let rows: Vec<TimelineRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS}, \
             (SELECT c.name FROM customers.contacts c \
              WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id) AS contact_name, \
             (SELECT d.property_title FROM customers.deals d \
              WHERE d.workspace_id = t.workspace_id AND d.id = t.deal_id) AS property_title \
             {matching} ORDER BY occurred_at DESC, id DESC LIMIT $5 OFFSET $6"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(only_records)
        .bind(record_kinds())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let items = rows
            .into_iter()
            .map(|row| {
                Ok(TimelineItem {
                    activity: row.activity.try_into()?,
                    contact_name: row.contact_name,
                    property_title: row.property_title,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok((items, total.unsigned_abs()))
    }

    async fn insert(&self, activity: &Activity, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let contact_id = match activity.data().content {
            ActivityContent::Record {
                target: ActivityTarget::Contact(id),
                ..
            } => Some(id),
            _ => None,
        };
        let mut tx = self.pool.begin().await?;
        targets::hold(
            &mut tx,
            activity.workspace_id(),
            contact_id,
            activity.deal_id(),
        )
        .await?;
        activities::insert(&mut tx, activity).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        before: &Activity,
        after: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if let ActivityContent::Record {
            target: ActivityTarget::Contact(id),
            ..
        } = after.data().content
        {
            contacts::hold(&mut tx, after.workspace_id(), &[id]).await?;
        }
        if !activities::update(&mut tx, before, after).await? {
            return Err(UseCaseError::NotFound("activity"));
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(&self, activity: &Activity, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let removed = sqlx::query(
            "UPDATE customers.activities SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(activity.workspace_id())
        .bind(activity.id())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("activity"));
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
