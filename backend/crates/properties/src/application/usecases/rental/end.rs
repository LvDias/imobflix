use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change::Change;
use super::{RentalDesk, RentalView};
use crate::enterprise::entities::EndingForm;
use crate::enterprise::value_objects::{RentalEventKind, Status};

pub struct EndRentalRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub form: EndingForm,
}

pub struct EndRentalResponse {
    pub data: RentalView,
}

pub struct EndRentalUseCase {
    desk: RentalDesk,
}

impl EndRentalUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EndRentalRequest,
    ) -> Result<EndRentalResponse, UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let after = found
            .rental
            .ended(request.version, request.form, found.today)?;
        let change = Change {
            status: Some(Status::OffMarket),
            ..Change::new(after, RentalEventKind::Ended)
        };
        let data = self.desk.save(actor, found, change).await?;
        Ok(EndRentalResponse { data })
    }
}
