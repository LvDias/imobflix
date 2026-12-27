use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{AddressRequests, not_found, record};
use crate::application::door::ACT;
use crate::application::ports::FullAddress;
use crate::application::repositories::traits::{Ending, Party};
use crate::enterprise::entities::EndCause;

/// It has no `Debug`, so that no log ever writes it.
pub struct Opened {
    pub address: FullAddress,
    pub released_until: Date,
}

impl AddressRequests {
    /// In this order, which no change may turn round (criterion 29): the address is read with its gate; the request is
    /// locked, and its state and its numbers are checked again; the day and the audit are stored; and only then it is
    /// answered. Whatever fails, no address leaves, and every refusal is the same.
    pub async fn open(
        &self,
        actor: &Actor,
        id: Result<Uuid, UseCaseError>,
    ) -> Result<Opened, UseCaseError> {
        actor.require_change()?;
        let entered = self.door.enter(actor, ACT).await?;
        let id = id?;
        let party = Party::Asker(actor.workspace_id());
        let member_id = self.member(actor).await?;
        let request = self.requests.find(party, id).await?.ok_or_else(not_found)?;
        if !request.clone().at(clock::now()).is_released() {
            return Err(not_found());
        }
        let asked_on = clock::business_date(request.asked_at);
        let (offer_id, reader_epoch) = (request.offer_id, request.reader_epoch);
        let addresses = &self.ports.addresses;
        let address = addresses
            .read(&entered.reader, offer_id, asked_on, reader_epoch)
            .await?;
        let Some(address) = address else {
            // An old number is final, and both sides read that it ended. A gate that is only shut writes nothing.
            if let Some(cause) = self.dead(&request).await? {
                self.end_dead(id, cause).await?;
            }
            return Err(not_found());
        };

        let locked = self.requests.lock(party, id).await?;
        let locked = locked.ok_or_else(not_found)?;
        let now = clock::now();
        let request = locked.request().clone().at(now);
        let Some(released_until) = request.released_until.filter(|_| request.is_released()) else {
            return Err(not_found());
        };
        if let Some(cause) = self.dead(&request).await? {
            drop(locked);
            self.end_dead(id, cause).await?;
            return Err(not_found());
        }
        let changes = AuditChanges::new().value("code", format!("IM-{:04}", request.property_code));
        let record = record(actor, AuditAction::Revealed, id, changes)?;
        locked.open_address(now, member_id, record).await?;
        Ok(Opened {
            address,
            released_until,
        })
    }

    async fn end_dead(&self, id: Uuid, cause: EndCause) -> Result<(), UseCaseError> {
        let ending = Ending::Request(id, cause);
        self.requests.end(ending, clock::now()).await.map(|_| ())
    }
}
