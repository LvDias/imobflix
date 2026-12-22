use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::Stage;
use crate::infra::database::stages;

pub struct PostgresStageRepository {
    pool: PgPool,
}

impl PostgresStageRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StageRepository for PostgresStageRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let stages = stages::list(&mut tx, workspace_id).await?;
        tx.commit().await?;
        Ok(stages)
    }
}
