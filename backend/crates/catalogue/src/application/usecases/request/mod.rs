mod answering;
mod asking;
mod opening;
mod reading;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError, clock,
};
use uuid::Uuid;

use super::super::door::{CatalogueDoor, Entered, not_found};
use super::super::ports::{Broker, EpochCause, OfferCaptor};
use super::super::repositories::traits::{ParticipantRepository, RequestRepository};
use crate::context::CataloguePorts;
use crate::enterprise::entities::{AddressRequest, EndCause};

pub use answering::Release;
pub use asking::Ask;
pub use opening::Opened;
pub use reading::{NewsKind, Notices, ReceivedRequest};

/// What the asker may read. Without a captor, the offer is not for this account now.
pub struct SentRequest {
    pub request: AddressRequest,
    pub captor: Option<SentCaptor>,
}

pub struct SentCaptor {
    pub broker: Broker,
    /// Only while the address is released, and with the numbers of the two accounts as when it was asked.
    pub whatsapp: Option<String>,
}

/// Section 6 of `docs/product/catalogue.md`. What was sent is read after the door, so that who does not take part gets
/// the same answer whatever they send.
#[derive(Clone)]
pub struct AddressRequests {
    door: CatalogueDoor,
    ports: CataloguePorts,
    participants: Arc<dyn ParticipantRepository>,
    requests: Arc<dyn RequestRepository>,
}

impl AddressRequests {
    pub fn new(
        door: CatalogueDoor,
        ports: CataloguePorts,
        participants: Arc<dyn ParticipantRepository>,
        requests: Arc<dyn RequestRepository>,
    ) -> Self {
        Self {
            door,
            ports,
            participants,
            requests,
        }
    }

    /// Of the offers that this account sees now, in one reading.
    async fn captors(
        &self,
        entered: &Entered,
        offer_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, (OfferCaptor, Broker)>, UseCaseError> {
        if offer_ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let offers = &self.ports.offers;
        let captors = offers.captors_of(&entered.reader, offer_ids).await?;
        let known = captors.into_iter().filter_map(|(offer_id, captor)| {
            let mut brokers = entered.brokers.iter();
            let broker = brokers.find(|broker| broker.workspace_id == captor.workspace_id)?;
            Some((offer_id, (captor, broker.clone())))
        });
        Ok(known.collect())
    }

    /// For the copy of one's own data: the captors that the list of this account names now, and no other.
    pub async fn captors_named_to(
        &self,
        workspace_id: Uuid,
        offer_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, Broker>, UseCaseError> {
        let Some(entered) = self.door.entered(workspace_id).await? else {
            return Ok(BTreeMap::new());
        };
        let captors = self.captors(&entered, offer_ids).await?.into_iter();
        Ok(captors
            .map(|(offer_id, (_, broker))| (offer_id, broker))
            .collect())
    }

    /// The ones among these whose two accounts have the numbers of when it was asked (criterion 29), in one reading.
    pub async fn with_numbers_of_now(
        &self,
        requests: &[AddressRequest],
    ) -> Result<BTreeSet<Uuid>, UseCaseError> {
        let accounts: BTreeSet<Uuid> = requests
            .iter()
            .flat_map(|request| {
                [
                    Some(request.captor_workspace_id),
                    request.asker_workspace_id,
                ]
            })
            .flatten()
            .collect();
        let accounts: Vec<Uuid> = accounts.into_iter().collect();
        let numbers = self.ports.brokers.access_epochs(&accounts).await?;
        let is_same = |request: &&AddressRequest| {
            let asker = request.asker_workspace_id;
            numbers.get(&request.captor_workspace_id) == Some(&request.captor_epoch)
                && asker.is_some_and(|asker| numbers.get(&asker) == Some(&request.asker_epoch))
        };
        let same = requests.iter().filter(is_same);
        Ok(same.map(|request| request.id).collect())
    }

    async fn member(&self, actor: &Actor) -> Result<Uuid, UseCaseError> {
        let (workspace_id, user_id) = (actor.workspace_id(), actor.user_id());
        let member_id = self.ports.brokers.member_of(workspace_id, user_id).await?;
        member_id.ok_or(UseCaseError::Forbidden)
    }

    async fn sent_one(
        &self,
        entered: &Entered,
        request: AddressRequest,
    ) -> Result<SentRequest, UseCaseError> {
        let mut sent = self.sent(entered, vec![request]).await?;
        let lost = || UseCaseError::Internal("the request sent was lost".into());
        sent.pop().ok_or_else(lost)
    }

    async fn sent(
        &self,
        entered: &Entered,
        requests: Vec<AddressRequest>,
    ) -> Result<Vec<SentRequest>, UseCaseError> {
        let now = clock::now();
        let requests: Vec<_> = requests
            .into_iter()
            .map(|request| request.at(now))
            .collect();
        let offer_ids: Vec<_> = requests.iter().map(|request| request.offer_id).collect();
        let captors = self.captors(entered, &offer_ids).await?;
        let released = requests.iter().filter(|request| request.is_released());
        let to_talk_to: Vec<_> = released
            .filter_map(|request| captors.get(&request.offer_id))
            .map(|(captor, _)| captor.workspace_id)
            .collect();
        let whatsapps = self.participants.whatsapps(&to_talk_to).await?;
        let same = self.with_numbers_of_now(&requests).await?;
        let sent = requests.into_iter().map(|request| {
            let captor = captors.get(&request.offer_id);
            let captor = captor.map(|(captor, broker)| SentCaptor {
                broker: broker.clone(),
                whatsapp: whatsapps
                    .get(&captor.workspace_id)
                    .filter(|_| request.is_released() && same.contains(&request.id))
                    .cloned(),
            });
            SentRequest { request, captor }
        });
        Ok(sent.collect())
    }

    /// Why a live request never opens nor is released any more: one of its three numbers is old, or another
    /// authorization took the place of the one confirmed. Neither is undone, so an answer is good for ever. What may come
    /// back, as an authorization that only expired, is of the gate and never of here.
    async fn dead(&self, request: &AddressRequest) -> Result<Option<EndCause>, UseCaseError> {
        let Some(asker) = request.asker_workspace_id else {
            return Ok(Some(EndCause::AccountErased));
        };
        let asked_on = clock::business_date(request.asked_at);
        let accesses = &self.ports.accesses;
        let Some(now) = accesses.current(request.offer_id, asker, asked_on).await? else {
            return Ok(Some(EndCause::OfferClosed));
        };
        if now.epoch != request.reader_epoch {
            return Ok(Some(match now.cause {
                Some(EpochCause::Address) => EndCause::Address,
                Some(EpochCause::Audience) => EndCause::Audience,
                Some(EpochCause::OfferClosed) => EndCause::OfferClosed,
                Some(EpochCause::AuthorizationOrOwner) | None => EndCause::AuthorizationOrOwner,
            }));
        }
        if !now.had_authorization {
            return Ok(Some(EndCause::AuthorizationOrOwner));
        }
        let same = self
            .with_numbers_of_now(std::slice::from_ref(request))
            .await?;
        Ok(same.is_empty().then_some(EndCause::Participation))
    }
}

fn record(
    actor: &Actor,
    action: AuditAction,
    request_id: Uuid,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(actor, action, "catalogue_request", request_id, changes)
        .into_event(actor.workspace_id())
}
