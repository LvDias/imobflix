use async_trait::async_trait;
use shared_kernel::{Actor, Channel, UseCaseError};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::departure_hold::{self, HoldEnd};
use crate::application::repositories::traits::{HeldDeal, HoldRepository};

pub struct PostgresHoldRepository {
    pool: PgPool,
}

impl PostgresHoldRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl HoldRepository for PostgresHoldRepository {
    async fn expired(&self, today: Date) -> Result<Vec<HeldDeal>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT workspace_id, departure_id, deal_id FROM customers.departure_deals \
             WHERE status = 'held' AND held_until < $1 ORDER BY held_until, departure_id, deal_id",
        )
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(workspace_id, departure_id, deal_id)| HeldDeal {
                workspace_id,
                departure_id,
                deal_id,
            })
            .collect())
    }

    async fn expire(&self, held: HeldDeal, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let HeldDeal {
            workspace_id,
            departure_id,
            deal_id,
        } = held;
        // Nobody signed in did it.
        let actor = Actor::new(Uuid::nil(), workspace_id, Vec::new(), Channel::System);
        let mut tx = self.pool.begin().await?;
        departure_hold::hold_customers(&mut tx, workspace_id, deal_id).await?;
        sqlx::query(
            "SELECT FROM customers.deals WHERE workspace_id = $1 AND id = $2 FOR NO KEY UPDATE",
        )
        .bind(workspace_id)
        .bind(deal_id)
        .execute(&mut *tx)
        .await?;
        let end = HoldEnd::Expired;
        departure_hold::end(&mut tx, &actor, deal_id, Some(departure_id), end, now).await?;
        tx.commit().await?;
        Ok(())
    }
}
