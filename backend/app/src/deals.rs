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
        let rows: Vec<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT d.id, d.property_title, (SELECT c.name FROM customers.deal_parties p \
             JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
             WHERE $3 AND p.workspace_id = d.workspace_id AND p.deal_id = d.id \
             AND p.role = 'buyer' AND c.deleted_at IS NULL ORDER BY p.position LIMIT 1) \
             FROM customers.deals d \
             WHERE d.workspace_id = $1 AND d.id = ANY ($2) AND d.deleted_at IS NULL",
        )
        .bind(actor.workspace_id())
        .bind(deal_ids)
        .bind(actor.require("customer:read").is_ok())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(deal_id, property_title, buyer_name)| DealName {
                deal_id,
                property_title,
                buyer_name,
            })
            .collect())
    }
}
