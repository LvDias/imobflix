use std::collections::BTreeMap;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{Found, MonthDesk};
use crate::application::ports::OwnerContact;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{MonthAction, MonthLedger, MonthSheet, Rental, RentalMonth};
use crate::enterprise::value_objects::RentReceiver;

pub struct GetMonthRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub month: RentalMonth,
}

pub struct MonthView {
    /// What this person may do in it now.
    pub actions: Vec<MonthAction>,
    pub sheet: MonthSheet,
    pub rental: Rental,
    pub ledger: MonthLedger,
    /// Of the rental of today, and whoever left it and received a transfer of the month. Without the ones who
    /// were anonymized, and empty when the tenant pays the landlord.
    pub landlords: Vec<OwnerContact>,
    /// What to transfer now to each landlord of today. Nobody without the percentages, or while they are not the
    /// ones that a transfer of the month was made by.
    pub proposed: BTreeMap<Uuid, i64>,
    pub have_shares_changed: bool,
    /// To write to, about a late rent that goes through the broker, and only who the actor may open: nobody
    /// says why another one is not here.
    pub late_tenants: Vec<OwnerContact>,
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
        let found = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        let sheet = found.sheet(request.month)?;
        let can_change = found.can_change(actor);
        let Found {
            rental,
            ledger,
            today,
            ..
        } = found;
        let ledger = ledger.ok_or(UseCaseError::NotFound("property rental month"))?;
        let actions = match can_change {
            true => sheet.actions(&rental, &ledger),
            false if actor.require(WRITE).is_ok() => sheet.actions_after_an_erasure(),
            false => vec![],
        };
        let mut ids = match sheet.account.rent_receiver {
            RentReceiver::Broker => rental.record().terms.landlord_ids.clone(),
            RentReceiver::Landlord => vec![],
        };
        ids.extend(sheet.account.records.transfers.iter().map(|(id, _)| *id));
        ids.sort_unstable();
        ids.dedup();
        let directory = &desk.rental_desk.owner_directory;
        let landlords = directory.list(actor, &ids).await?;
        let is_by_broker = sheet.account.rent_receiver == RentReceiver::Broker;
        let mut shares = desk.rental_desk.shares(&rental);
        let first_transfer_at = sheet.account.records.first_transfer_at;
        let set_at = rental.record().shares_set_at;
        let have_shares_changed = is_by_broker
            && !shares.is_empty()
            && first_transfer_at
                .zip(set_at)
                .is_some_and(|(first, set)| first < set);
        if !is_by_broker || have_shares_changed {
            shares.clear();
        }
        let mut late_tenants = match is_by_broker && sheet.is_late(today) {
            true => {
                let ids = &rental.record().terms.tenant_ids;
                directory.list(actor, ids).await?
            }
            false => vec![],
        };
        late_tenants.retain(|tenant| !tenant.is_removed);
        Ok(MonthView {
            proposed: sheet.account.proposed(&shares),
            have_shares_changed,
            actions,
            sheet,
            rental,
            ledger,
            landlords,
            late_tenants,
            today,
        })
    }
}
