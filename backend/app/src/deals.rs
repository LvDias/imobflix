use async_trait::async_trait;
use finance::{DealDirectory, DealName};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

pub struct CustomersDealDirectory {
    pool: PgPool,
}

impl CustomersDealDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DealDirectory for CustomersDealDirectory {
    async fn names(&self, actor: &Actor, deal_ids: &[Uuid]) -> Result<Vec<DealName>, UseCaseError> {
        Ok(customers::deal_names(&self.pool, actor, deal_ids)
            .await?
            .into_iter()
            .map(|deal| DealName {
                deal_id: deal.deal_id,
                property_title: deal.property_title,
                buyer_name: deal.buyer_name,
            })
            .collect())
    }
}
