use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::change::Change;
use super::{RentalDesk, RentalView};
use crate::enterprise::entities::RentalTerms;
use crate::enterprise::value_objects::RentalEventKind;

pub struct CorrectRentalRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub terms: RentalTerms,
    pub ended_on: Option<Date>,
    pub confirms_new_ended_on: bool,
}

pub struct CorrectRentalResponse {
    pub data: RentalView,
}

pub struct CorrectRentalUseCase {
    desk: RentalDesk,
}

impl CorrectRentalUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectRentalRequest,
    ) -> Result<CorrectRentalResponse, UseCaseError> {
        let (property_id, id) = (request.property_id, request.id);
        let found = self.desk.found(actor, property_id, id).await?;
        let after = found.rental.corrected(
            request.version,
            request.terms,
            request.ended_on,
            request.confirms_new_ended_on,
            found.today,
        )?;
        let fields = found.rental.changed_fields(&after);
        let data = if fields.is_empty() {
            self.desk.view(actor, property_id, id).await?
        } else {
            let change = Change {
                fields,
                ..Change::new(after, RentalEventKind::Corrected)
            };
            self.desk.save(actor, found, change).await?
        };
        Ok(CorrectRentalResponse { data })
    }
}
