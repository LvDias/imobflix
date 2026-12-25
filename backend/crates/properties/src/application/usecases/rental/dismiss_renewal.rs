use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::RentalDesk;
use super::change::Change;
use crate::enterprise::value_objects::RentalEventKind;

pub struct DismissRentalRenewalRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
}

pub struct DismissRentalRenewalUseCase {
    desk: RentalDesk,
}

impl DismissRentalRenewalUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    /// For the whole account, until the end of the rental changes. The audit says who.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: DismissRentalRenewalRequest,
    ) -> Result<(), UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let after = found.rental.without_renewal_notice(request.version)?;
        let change = Change {
            kind: None,
            ..Change::new(after, RentalEventKind::Corrected)
        };
        self.desk.save(actor, found, change).await?;
        Ok(())
    }
}
