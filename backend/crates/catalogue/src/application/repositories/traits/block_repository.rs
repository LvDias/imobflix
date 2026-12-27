use std::collections::BTreeSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// The accounts that our team closed the catalogue to. Written only by a script of `docs/ops/`.
#[async_trait]
pub trait BlockRepository: Send + Sync {
    async fn blocked(&self, workspace_ids: &[Uuid]) -> Result<BTreeSet<Uuid>, UseCaseError>;
}
