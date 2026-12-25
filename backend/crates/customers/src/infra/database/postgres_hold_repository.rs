use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, Channel, UseCaseError};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::departure_hold::{self, Held, HoldEnd};
use super::owned_properties::OwnedProperties;
use super::{hold_facts, membership};
use crate::application::repositories::traits::{HeldDeal, HoldRelease, HoldRepository};
use crate::application::scope::Scope;

pub struct PostgresHoldRepository {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresHoldRepository {
    pub fn new(pool: PgPool, properties: Arc<dyn OwnedProperties>) -> Self {
        Self { pool, properties }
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
        departure_hold::hold_customers(&mut tx, (workspace_id, deal_id), Held::default()).await?;
        sqlx::query(
            "SELECT FROM customers.deals WHERE workspace_id = $1 AND id = $2 FOR NO KEY UPDATE",
        )
        .bind(workspace_id)
        .bind(deal_id)
        .execute(&mut *tx)
        .await?;
        let by = (&actor, self.properties.as_ref());
        let end = HoldEnd::Expired;
        departure_hold::end(&mut tx, by, deal_id, Some(departure_id), end, now).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn release(
        &self,
        actor: &Actor,
        release: HoldRelease,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let scope = Scope::from(actor);
        let (workspace_id, deal_id) = (scope.workspace_id(), release.deal_id);
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        departure_hold::hold_customers(&mut tx, (workspace_id, deal_id), Held::default()).await?;
        let version: i64 = sqlx::query_scalar(
            "SELECT version FROM customers.deals WHERE workspace_id = $1 AND id = $2 \
             AND deleted_at IS NULL AND transferred_at IS NULL FOR NO KEY UPDATE",
        )
        .bind(workspace_id)
        .bind(deal_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("deal"))?;
        if version != release.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        if !departure_hold::is_held(&mut tx, (workspace_id, deal_id)).await? {
            return Err(UseCaseError::Refused(
                "Este negócio não está retido.".into(),
            ));
        }
        let by = scope.agency_member_id();
        hold_facts::end_all(&mut tx, workspace_id, &[deal_id], by, now).await?;
        let how = HoldEnd::Released;
        let by = (actor, self.properties.as_ref());
        let takes = departure_hold::end(&mut tx, by, deal_id, None, how, now).await?;
        departure_hold::refuse_unconfirmed(takes, release.confirmed)?;
        tx.commit().await?;
        Ok(())
    }
}
