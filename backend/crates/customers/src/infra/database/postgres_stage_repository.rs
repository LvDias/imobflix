use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::membership;
use crate::application::repositories::traits::StageRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Funnel, Stage};
use crate::infra::database::stages;

pub struct PostgresStageRepository {
    pool: PgPool,
    rent_funnel_enabled: bool,
}

impl PostgresStageRepository {
    pub fn new(pool: PgPool, rent_funnel_enabled: bool) -> Self {
        Self {
            pool,
            rent_funnel_enabled,
        }
    }
}

#[async_trait]
impl StageRepository for PostgresStageRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let stages = stages::list(&mut tx, workspace_id, self.rent_funnel_enabled).await?;
        tx.commit().await?;
        Ok(stages)
    }

    async fn save(
        &self,
        scope: Scope,
        before: &Funnel,
        after: &Funnel,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        stages::save(&mut tx, before, after).await?;
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
