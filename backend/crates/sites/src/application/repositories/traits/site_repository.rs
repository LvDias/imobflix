use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::SiteAddress;

#[async_trait]
pub trait SiteRepository: Send + Sync {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Site>, UseCaseError>;

    /// By the address of now or by one that it had.
    async fn find_by_address(&self, address: &SiteAddress) -> Result<Option<Site>, UseCaseError>;

    async fn find_by_portrait(&self, portrait_key: Uuid) -> Result<Option<Site>, UseCaseError>;

    /// The ones that this account may take, in the same order: nobody else has or had them.
    async fn available(
        &self,
        workspace_id: Uuid,
        addresses: &[SiteAddress],
    ) -> Result<Vec<SiteAddress>, UseCaseError>;

    /// A conflict when it is not the version right after the stored one. Without the address and the
    /// look.
    async fn save(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError>;

    /// As `save`, with the address. `false`, and nothing saved, when it is not available.
    async fn save_address(&self, site: &Site, event: &OutboxEvent) -> Result<bool, UseCaseError>;

    /// As `save`, with the look and the one before.
    async fn save_look(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError>;

    async fn record(&self, event: &OutboxEvent) -> Result<(), UseCaseError>;
}
