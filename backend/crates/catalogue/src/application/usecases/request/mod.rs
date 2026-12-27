mod answering;
mod asking;
mod opening;
mod reading;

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
pub use reading::{News, NewsKind, Notices, ReceivedPage, ReceivedRequest, SentPage};

/// What the asker may read. Without a captor, the offer is not for this account now.
pub struct SentRequest {
    pub request: AddressRequest,
    pub captor: Option<SentCaptor>,
}

pub struct SentCaptor {
    pub broker: Broker,
    /// Only while the address is released.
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

    /// Of an offer that this account sees now.
    async fn captor(
        &self,
        entered: &Entered,
        offer_id: Uuid,
    ) -> Result<Option<(OfferCaptor, Broker)>, UseCaseError> {
        let captor = self
            .ports
            .offers
            .captor_of(&entered.reader, offer_id)
            .await?;
        let known = captor.and_then(|captor| {
            let mut brokers = entered.brokers.iter();
            let broker = brokers.find(|broker| broker.workspace_id == captor.workspace_id);
            broker.cloned().map(|broker| (captor, broker))
        });
        Ok(known)
    }

    async fn member(&self, actor: &Actor) -> Result<Uuid, UseCaseError> {
        let (workspace_id, user_id) = (actor.workspace_id(), actor.user_id());
        let member_id = self.ports.brokers.member_of(workspace_id, user_id).await?;
        member_id.ok_or(UseCaseError::Forbidden)
    }

    async fn sent(
        &self,
        entered: &Entered,
        request: AddressRequest,
    ) -> Result<SentRequest, UseCaseError> {
        let request = request.at(clock::now());
        let captor = match self.captor(entered, request.offer_id).await? {
            None => None,
            Some((_, broker)) => {
                let whatsapp = if request.is_released() {
                    let participant = self.participants.find(broker.workspace_id).await?;
                    participant.map(|participant| participant.partner_whatsapp)
                } else {
                    None
                };
                Some(SentCaptor { broker, whatsapp })
            }
        };
        Ok(SentRequest { request, captor })
    }

    /// Why a live request never opens nor is released any more: one of its three numbers is old, or another
    /// authorization was in force for a day. No number goes down, so an answer is good for ever.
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
                Some(EpochCause::AuthorizationOrOwner) | None => EndCause::AuthorizationOrOwner,
            }));
        }
        if !now.had_authorization {
            return Ok(Some(EndCause::AuthorizationOrOwner));
        }
        let captor = request.captor_workspace_id;
        let numbers = self.ports.brokers.access_epochs(&[captor, asker]).await?;
        let is_same = numbers.get(&captor) == Some(&request.captor_epoch)
            && numbers.get(&asker) == Some(&request.asker_epoch);
        Ok((!is_same).then_some(EndCause::Participation))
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
