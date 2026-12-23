use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct DealName {
    pub deal_id: Uuid,
    pub property_title: Option<String>,
    pub buyer_name: Option<String>,
}

#[async_trait]
pub trait DealDirectory: Send + Sync {
    async fn names(&self, actor: &Actor, deal_ids: &[Uuid]) -> Result<Vec<DealName>, UseCaseError>;
}
