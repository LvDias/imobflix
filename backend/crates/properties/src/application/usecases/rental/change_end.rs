use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::change::Change;
use super::{RentalDesk, RentalView};
use crate::enterprise::value_objects::RentalEventKind;

pub struct ChangeRentalEndRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    /// Without one it goes on without an end.
    pub ends_on: Option<Date>,
}

pub struct ChangeRentalEndResponse {
    pub data: RentalView,
}

pub struct ChangeRentalEndUseCase {
    desk: RentalDesk,
}

impl ChangeRentalEndUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeRentalEndRequest,
    ) -> Result<ChangeRentalEndResponse, UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let (rental, today) = (&found.rental, found.today);
        let change = match request.ends_on {
            Some(ends_on) => {
                let after = rental.renewed(request.version, ends_on, today)?;
                Change::new(after, RentalEventKind::Renewed)
            }
            None => {
                let after = rental.without_end(request.version, today)?;
                Change::new(after, RentalEventKind::WentOnWithoutEnd)
            }
        };
        let data = self.desk.save(actor, found, change).await?;
        Ok(ChangeRentalEndResponse { data })
    }
}
