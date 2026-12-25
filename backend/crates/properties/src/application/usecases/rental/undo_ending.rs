use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::change::Change;
use super::{RentalDesk, RentalView};
use crate::enterprise::value_objects::{RentalEventKind, Status};

pub struct UndoRentalEndingRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
}

pub struct UndoRentalEndingResponse {
    pub data: RentalView,
}

pub struct UndoRentalEndingUseCase {
    desk: RentalDesk,
}

impl UndoRentalEndingUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoRentalEndingRequest,
    ) -> Result<UndoRentalEndingResponse, UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let after = found.rental.without_ending(request.version)?;
        if !found.property.data().purpose.has_rent() {
            return Err(UseCaseError::Refused(
                "Este imóvel é só para venda. Mude a finalidade antes de desfazer o encerramento."
                    .into(),
            ));
        }
        let change = Change {
            status: Some(Status::Rented),
            holds_everybody: true,
            ..Change::new(after, RentalEventKind::EndingUndone)
        };
        let data = self.desk.save(actor, found, change).await?;
        Ok(UndoRentalEndingResponse { data })
    }
}
