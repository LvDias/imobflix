use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::membership;
use crate::application::repositories::traits::LeadRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::Lead;
use crate::infra::database::leads;

pub struct PostgresLeadRepository {
    pool: PgPool,
}

impl PostgresLeadRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl LeadRepository for PostgresLeadRepository {
    async fn find_by_id(&self, scope: Scope, id: Uuid) -> Result<Option<Lead>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        leads::find(&mut conn, scope, id).await
    }

    async fn update(
        &self,
        scope: Scope,
        before: &Lead,
        after: &Lead,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        leads::update(&mut tx, before, after).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
