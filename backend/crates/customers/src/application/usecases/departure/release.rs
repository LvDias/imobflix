use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::{HoldRelease, HoldRepository};
use crate::application::scope::READ_ALL_PERMISSION;

pub struct ReleaseHoldRequest {
    pub deal_id: Uuid,
    pub version: i64,
    pub confirms_departure: bool,
}

/// The agency gives up a deal it holds because of a broker who left.
pub struct ReleaseHoldUseCase {
    pub holds: Arc<dyn HoldRepository>,
}

impl ReleaseHoldUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReleaseHoldRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;
        actor.require(READ_ALL_PERMISSION)?;
        let release = HoldRelease {
            deal_id: request.deal_id,
            version: request.version,
            confirms_departure: request.confirms_departure,
        };
        self.holds.release(actor, release, clock::now()).await
    }
}
