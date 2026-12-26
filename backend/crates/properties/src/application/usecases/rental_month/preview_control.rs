use shared_kernel::{Actor, UseCaseError};

use super::MonthDesk;
use super::set_control::SetMonthControlRequest;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{MonthMove, check_control};

/// What another control would change in the months, without saving anything.
pub struct PreviewMonthControlUseCase {
    desk: MonthDesk,
}

impl PreviewMonthControlUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetMonthControlRequest,
    ) -> Result<Vec<MonthMove>, UseCaseError> {
        actor.require(WRITE)?;
        let desk = &self.desk;
        let found = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        let (rental, ledger, today) = (&found.rental, found.ledger.as_ref(), found.today);
        if rental.record().version != request.rental_version {
            return Err(UseCaseError::Conflict("property rental".into()));
        }
        let control = request
            .control
            .adjusted(ledger, rental, request.payers_from, today)?;
        // A refusal of its own is told when saving.
        check_control(rental, ledger, &control, today)?;
        Ok(ledger.map_or(vec![], |ledger| {
            ledger.moves([rental, rental], &control, today)
        }))
    }
}
