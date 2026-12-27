use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Found, MonthDesk};
use crate::enterprise::entities::{MonthLedger, Rental, RentalMonth, first_month_bounds};

pub struct GetMonthControlRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
}

pub struct MonthControlView {
    pub rental: Rental,
    pub ledger: Option<MonthLedger>,
    /// The chosen one, or the one to propose.
    pub first_month: RentalMonth,
    pub bounds: [RentalMonth; 2],
    pub can_change: bool,
    /// From which a change may count. Empty while the months are off.
    pub months_to_change_from: Vec<RentalMonth>,
}

pub struct GetMonthControlUseCase {
    desk: MonthDesk,
}

impl GetMonthControlUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetMonthControlRequest,
    ) -> Result<MonthControlView, UseCaseError> {
        let desk = &self.desk;
        let found = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        let can_change = found.can_change(actor) && found.rental.has_new_months();
        let Found {
            rental,
            ledger,
            today,
            ..
        } = found;
        let bounds = first_month_bounds(&rental, ledger.as_ref(), today);
        let chosen = ledger.as_ref().map(|ledger| ledger.control.first_month);
        let [earliest, latest] = bounds;
        let months_to_change_from = ledger.as_ref().map_or(vec![], |ledger| {
            let control = &ledger.control;
            control.months_to_change_from(&rental, &ledger.stored, today)
        });
        Ok(MonthControlView {
            months_to_change_from,
            first_month: chosen
                .unwrap_or(RentalMonth::of(today))
                .clamp(earliest, latest),
            bounds,
            can_change,
            rental,
            ledger,
        })
    }
}
