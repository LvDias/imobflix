use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::MonthDesk;
use crate::application::audit::rental_event;
use crate::application::repositories::traits::MonthUpdate;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{MonthChange, MonthRefusal, RentalMonth};

pub struct ChangeMonthRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub month: RentalMonth,
    pub rental_version: i64,
    pub month_version: i64,
    /// None for a change that the month itself says to be done.
    pub action_id: Option<Uuid>,
    pub change: MonthChange,
}

/// Everything that is recorded, removed or changed in one month.
pub struct ChangeMonthUseCase {
    desk: MonthDesk,
    sends_fees: bool,
}

impl ChangeMonthUseCase {
    pub fn new(desk: MonthDesk, sends_fees: bool) -> Self {
        Self { desk, sends_fees }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeMonthRequest,
    ) -> Result<Option<MonthRefusal>, UseCaseError> {
        actor.require(WRITE)?;
        let desk = &self.desk;
        let found = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        // Never an amount, a day or a person.
        let changes = AuditChanges::new()
            .value("event", "month_changed")
            .value("month", request.month.to_string())
            .value("kind", request.change.kind());
        let update = MonthUpdate {
            rental: &found.rental,
            rental_version: request.rental_version,
            month_version: request.month_version,
            month: request.month,
            action_id: request.action_id,
            change: request.change,
            member_id: desk.rental_desk.property_desk.member_id(actor).await?,
            audit: rental_event(actor, AuditAction::Updated, &found.rental, changes)?,
            sends_fees: self.sends_fees,
        };
        desk.month_repository.change_month(update).await
    }
}
