pub mod change;
pub mod get;
pub mod get_control;
pub mod list;
pub mod list_changes;
pub mod list_of_account;
pub mod numbers;
pub mod preview_control;
pub mod set_control;
pub mod sum_account;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::property::require_documents;
use super::rental::RentalDesk;
use crate::application::repositories::traits::RentalMonthRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::{MonthLedger, MonthSheet, Property, Rental, RentalMonth};

#[derive(Clone)]
pub struct MonthDesk {
    pub rental_desk: RentalDesk,
    pub month_repository: Arc<dyn RentalMonthRepository>,
}

struct Found {
    property: Property,
    rental: Rental,
    ledger: Option<MonthLedger>,
    today: Date,
}

impl Found {
    /// The one that the function of the months gives, or that is already stored.
    fn sheet(&self, month: RentalMonth) -> Result<MonthSheet, UseCaseError> {
        let ledger = self.ledger.as_ref();
        let sheets = ledger.map_or(vec![], |ledger| ledger.sheets(&self.rental, self.today));
        let sheet = sheets.into_iter().find(|sheet| sheet.month == month);
        sheet.ok_or(UseCaseError::NotFound("property rental month"))
    }

    fn can_change(&self, actor: &Actor) -> bool {
        Scope::from(actor).can_edit(self.property.record())
            && self.property.record().anonymized_at.is_none()
            && self.rental.record().anonymized_parties == 0
    }
}

impl MonthDesk {
    async fn found(
        &self,
        actor: &Actor,
        property_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Found, UseCaseError> {
        require_documents(actor)?;

        let (workspace_id, desk) = (actor.workspace_id(), &self.rental_desk);
        let property = desk.property_desk.find(actor, property_id).await?.property;
        let rental = desk
            .rental_repository
            .find(workspace_id, property_id, rental_id)
            .await?
            .ok_or(UseCaseError::NotFound("property rental"))?;
        let ledger = self.month_repository.find_ledger(workspace_id, rental_id);
        Ok(Found {
            property,
            rental,
            ledger: ledger.await?,
            today: clock::business_date(clock::now()),
        })
    }
}
