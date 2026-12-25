use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change::Change;
use super::{RentalDesk, RentalView};
use crate::application::repositories::traits::AdjustmentChange;
use crate::enterprise::value_objects::RentalEventKind;

pub struct UndoRentalAdjustmentRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub adjustment_id: Uuid,
    pub version: i64,
}

pub struct UndoRentalAdjustmentResponse {
    pub data: RentalView,
}

pub struct UndoRentalAdjustmentUseCase {
    desk: RentalDesk,
}

impl UndoRentalAdjustmentUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoRentalAdjustmentRequest,
    ) -> Result<UndoRentalAdjustmentResponse, UseCaseError> {
        let adjustment_id = request.adjustment_id;
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let after = found
            .rental
            .without_adjustment(request.version, adjustment_id)?;
        let change = Change {
            adjustment: Some(AdjustmentChange::Undone(adjustment_id)),
            ..Change::new(after, RentalEventKind::AdjustmentUndone)
        };
        let data = self.desk.save(actor, found, change).await?;
        Ok(UndoRentalAdjustmentResponse { data })
    }
}
