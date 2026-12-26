use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::MonthDesk;
use crate::application::audit::rental_event;
use crate::application::repositories::traits::MonthControlUpdate;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{MonthControl, MonthRefusal, RentalMonth};

pub struct SetMonthControlRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub rental_version: i64,
    pub control: MonthControl,
    /// The month that another answer to who pays counts from.
    pub payers_from: Option<RentalMonth>,
}

/// Turns the months of a rental on, or adjusts them.
pub struct SetMonthControlUseCase {
    desk: MonthDesk,
}

impl SetMonthControlUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetMonthControlRequest,
    ) -> Result<Option<MonthRefusal>, UseCaseError> {
        actor.require(WRITE)?;
        let desk = &self.desk;
        let found = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        if found.rental.record().anonymized_parties > 0 {
            return Ok(Some(MonthRefusal::PersonErased));
        }
        if found.rental.record().version != request.rental_version {
            return Ok(Some(MonthRefusal::MonthChanged));
        }

        // The version of the rental says that this is still the control before the change.
        let before = found.ledger.as_ref().map(|ledger| &ledger.control);
        let control = request.control.adjusted(
            found.ledger.as_ref(),
            &found.rental,
            request.payers_from,
            found.today,
        )?;
        let event = match before {
            None => "months_turned_on",
            Some(_) => "months_adjusted",
        };
        let mut changes = AuditChanges::new().value("event", event);
        for field in before.map_or(vec![], |before| before.changed_fields(&control)) {
            changes = changes.changed(field);
        }
        let update = MonthControlUpdate {
            rental: &found.rental,
            control,
            member_id: desk.rental_desk.property_desk.member_id(actor).await?,
            audit: rental_event(actor, AuditAction::Updated, &found.rental, changes)?,
        };
        desk.month_repository.save_control(update).await
    }
}
