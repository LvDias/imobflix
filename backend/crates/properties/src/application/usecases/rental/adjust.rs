use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change::Change;
use super::{RentalDesk, RentalView};
use crate::application::repositories::traits::AdjustmentChange;
use crate::enterprise::entities::AdjustmentForm;
use crate::enterprise::value_objects::RentalEventKind;

pub struct AdjustRentalRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub form: AdjustmentForm,
}

pub struct AdjustRentalResponse {
    pub data: RentalView,
}

pub struct AdjustRentalUseCase {
    desk: RentalDesk,
}

impl AdjustRentalUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AdjustRentalRequest,
    ) -> Result<AdjustRentalResponse, UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let id = Uuid::now_v7();
        let after = found.rental.adjusted(request.version, id, request.form)?;
        let adjustment = after.record().adjustments.last().cloned();
        let change = Change {
            adjustment: adjustment.map(AdjustmentChange::Added),
            ..Change::new(after, RentalEventKind::Adjusted)
        };
        let data = self.desk.save(actor, found, change).await?;
        Ok(AdjustRentalResponse { data })
    }
}
