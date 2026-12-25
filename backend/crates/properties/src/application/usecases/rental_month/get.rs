use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{Found, MonthDesk};
use crate::application::ports::OwnerContact;
use crate::enterprise::entities::{MonthLedger, MonthSheet, Rental, RentalMonth};
use crate::enterprise::value_objects::RentReceiver;

pub struct GetMonthRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub month: RentalMonth,
}

pub struct MonthView {
    pub sheet: MonthSheet,
    pub rental: Rental,
    pub ledger: MonthLedger,
    /// Of the rental of today, and whoever left it and received a transfer of the month. Without the ones who
    /// were anonymized, and empty when the tenant pays the landlord.
    pub landlords: Vec<OwnerContact>,
    pub today: Date,
}

pub struct GetMonthUseCase {
    desk: MonthDesk,
}

impl GetMonthUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetMonthRequest,
    ) -> Result<MonthView, UseCaseError> {
        let desk = &self.desk;
        let Found {
            rental,
            ledger,
            today,
            ..
        } = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        let no_month = || UseCaseError::NotFound("property rental month");
        let ledger = ledger.ok_or_else(no_month)?;
        let sheets = ledger.sheets(&rental, today);
        let sheet = sheets
            .into_iter()
            .find(|sheet| sheet.month == request.month)
            .ok_or_else(no_month)?;
        let mut ids = match sheet.account.rent_receiver {
            RentReceiver::Broker => rental.record().terms.landlord_ids.clone(),
            RentReceiver::Landlord => vec![],
        };
        ids.extend(sheet.account.records.transfers.iter().map(|(id, _)| *id));
        ids.sort_unstable();
        ids.dedup();
        let landlords = desk.rental_desk.owner_directory.list(actor, &ids).await?;
        Ok(MonthView {
            sheet,
            rental,
            ledger,
            landlords,
            today,
        })
    }
}
