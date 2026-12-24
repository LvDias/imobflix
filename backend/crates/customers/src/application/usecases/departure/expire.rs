use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::OffsetDateTime;

use crate::application::repositories::traits::HoldRepository;

/// Ends the holds whose term passed: the customer of the broker leaves the agency.
pub struct ExpireHoldsUseCase {
    pub holds: Arc<dyn HoldRepository>,
}

impl ExpireHoldsUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for held in self.holds.expired(clock::business_date(now)).await? {
            if let Err(error) = self.holds.expire(held, now).await {
                let deal_id = held.deal_id;
                tracing::error!(%deal_id, %error, "a held deal did not end, will run again");
            }
        }
        Ok(())
    }
}
