use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::owned_properties::{OwnedProperties, has_properties_that_wait};
use super::postgres_waiting_term_repository::waiting_of;
use crate::application::repositories::traits::{DepartureNoticeRepository, Untold};
use crate::enterprise::entities::WaitingTerm;

pub struct PostgresDepartureNoticeRepository {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresDepartureNoticeRepository {
    pub fn new(pool: PgPool, properties: Arc<dyn OwnedProperties>) -> Self {
        Self { pool, properties }
    }
}

#[async_trait]
impl DepartureNoticeRepository for PostgresDepartureNoticeRepository {
    async fn untold(&self) -> Result<Vec<Untold>, UseCaseError> {
        // Who was not copied yet waits too.
        let rows: Vec<(Uuid, Uuid, i64, OffsetDateTime)> = sqlx::query_as(
            "SELECT d.user_id, md5(concat_ws(' ', d.user_id, extract(epoch FROM max(l.left_at)), count(*)))::uuid, \
             count(*), max(l.left_at) \
             FROM customers.departures d JOIN customers.departure_contacts l ON l.departure_id = d.id \
             JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             LEFT JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
             WHERE l.left_at IS NOT NULL AND (k.content IS NOT NULL OR (k.id IS NULL AND c.anonymized_at IS NULL)) \
             GROUP BY d.user_id HAVING bool_or(d.told_at IS NULL OR l.left_at > d.told_at) ORDER BY d.user_id",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut conn = self.pool.acquire().await?;
        let mut untold = Vec::with_capacity(rows.len());
        for (user_id, email_id, customers, last_left_at) in rows {
            let properties = self.properties.as_ref();
            let has_properties = has_properties_that_wait(&mut conn, properties, user_id).await?;
            untold.push(Untold {
                user_id,
                email_id,
                customers,
                has_properties,
                last_left_at,
            });
        }
        Ok(untold)
    }

    async fn terms_of(&self, user_id: Uuid) -> Result<Vec<WaitingTerm>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        // Before the packages: who is copied in between counts twice, and never none.
        let not_copied: Vec<OffsetDateTime> = sqlx::query_scalar(
            "SELECT l.left_at FROM customers.departures d \
             JOIN customers.departure_contacts l ON l.departure_id = d.id \
             JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             WHERE d.user_id = $1 AND l.left_at IS NOT NULL AND c.anonymized_at IS NULL \
             AND NOT EXISTS (SELECT FROM customers.departure_packages k \
             WHERE k.departure_id = l.departure_id AND k.contact_id = l.contact_id)",
        )
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
        let departures: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT workspace_id, id FROM customers.departures WHERE user_id = $1")
                .bind(user_id)
                .fetch_all(&mut *conn)
                .await?;
        let copied = waiting_of(&mut conn, self.properties.as_ref(), Some(&departures)).await?;
        let not_copied = not_copied.into_iter().map(clock::business_date);
        Ok(not_copied
            .map(WaitingTerm::since)
            .chain(copied.into_iter().map(|waiting| waiting.term))
            .collect())
    }

    async fn claim(&self, user_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let claimed = sqlx::query(
            "UPDATE customers.departures SET tell_attempts = tell_attempts + 1, next_tell_at = $2 + \
             least(interval '5 minutes' * power(2, least(tell_attempts, 6)), interval '4 hours') \
             WHERE user_id = $1 AND (next_tell_at IS NULL OR next_tell_at <= $2)",
        )
        .bind(user_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(claimed.rows_affected() > 0)
    }

    async fn told(&self, user_id: Uuid, last_left_at: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.departures SET told_at = $2, tell_attempts = 0 WHERE user_id = $1",
        )
        .bind(user_id)
        .bind(last_left_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
