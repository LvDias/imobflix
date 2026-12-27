use std::collections::BTreeSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::BlockRepository;

pub struct PostgresBlockRepository {
    pool: PgPool,
}

impl PostgresBlockRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl BlockRepository for PostgresBlockRepository {
    async fn blocked(&self, workspace_ids: &[Uuid]) -> Result<BTreeSet<Uuid>, UseCaseError> {
        let found: Vec<Uuid> = sqlx::query_scalar(
            "SELECT workspace_id FROM catalogue.blocks WHERE workspace_id = ANY($1)",
        )
        .bind(workspace_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(found.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrations = false)]
    async fn only_the_blocked_ones_that_were_asked_about_come_back(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let [blocked, other, free] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        sqlx::query("INSERT INTO catalogue.blocks SELECT unnest($1::uuid[]), now()")
            .bind(vec![blocked, other])
            .execute(&pool)
            .await
            .unwrap();
        let repository = PostgresBlockRepository::new(pool);
        let found = repository.blocked(&[blocked, free]).await.unwrap();
        assert_eq!(found, BTreeSet::from([blocked]));
    }
}
