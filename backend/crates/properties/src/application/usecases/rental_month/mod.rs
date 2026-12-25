pub mod get;
pub mod get_control;
pub mod list;
pub mod set_control;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::property::require_documents;
use super::rental::RentalDesk;
use crate::application::repositories::traits::RentalMonthRepository;
use crate::enterprise::entities::{MonthLedger, Property, Rental};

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
