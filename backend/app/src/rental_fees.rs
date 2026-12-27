use async_trait::async_trait;
use finance::{EarnedFee, RentalFeeDirectory, RentalFeeKind};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PropertiesRentalFees(pub PgPool);

#[async_trait]
impl RentalFeeDirectory for PropertiesRentalFees {
    async fn earned(
        &self,
        workspace_id: Uuid,
        record_ids: &[Uuid],
    ) -> Result<Vec<EarnedFee>, UseCaseError> {
        Ok(properties::rental_fees(&self.0, workspace_id, record_ids)
            .await?
            .into_iter()
            .map(|fee| EarnedFee {
                record_id: fee.record_id,
                kind: match fee.kind {
                    properties::RentalFeeKind::Administration => RentalFeeKind::Administration,
                    properties::RentalFeeKind::Brokerage => RentalFeeKind::Brokerage,
                },
                property_code: fee.property_code,
                month: fee.month,
                happened_on: fee.happened_on,
                amount_cents: fee.amount_cents,
            })
            .collect())
    }
}
