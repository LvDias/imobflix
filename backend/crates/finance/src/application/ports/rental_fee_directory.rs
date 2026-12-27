use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::EarnedFee;

#[async_trait]
pub trait RentalFeeDirectory: Send + Sync {
    /// What these records of the rentals are worth now. The ones that do not exist any more are left out.
    /// It checks no permission: who has `finance:access` sees the code of the property of a fee, and nothing else.
    async fn earned(
        &self,
        workspace_id: Uuid,
        record_ids: &[Uuid],
    ) -> Result<Vec<EarnedFee>, UseCaseError>;
}
