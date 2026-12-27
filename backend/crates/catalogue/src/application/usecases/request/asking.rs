use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::{AddressRequests, SentRequest, not_found, record};
use crate::application::door::ACT;
use crate::application::repositories::traits::{Asked, NewRequest};
use crate::enterprise::entities::{AddressRequest, Reason, Status, creci_written};

const VALID_FOR: Duration = Duration::days(7);

pub struct Ask {
    pub offer_id: Uuid,
    pub action_id: Uuid,
    pub reason: Reason,
}

fn refused<T>(message: impl Into<String>) -> Result<T, UseCaseError> {
    Err(UseCaseError::Refused(message.into()))
}

impl AddressRequests {
    pub async fn ask(
        &self,
        actor: &Actor,
        ask: Result<Ask, UseCaseError>,
    ) -> Result<SentRequest, UseCaseError> {
        actor.require_change()?;
        let entered = self.door.enter(actor, ACT).await?;
        let ask = ask?;
        let asker = actor.workspace_id();
        // First of all: after a lost answer the offer may be out, or its captor full.
        if let Some(first) = self.requests.by_action(asker, ask.action_id).await? {
            is_the_same(&first, &ask)?;
            return self.sent_one(&entered, first).await;
        }

        let offers = &self.ports.offers;
        let captor = offers.captor_of(&entered.reader, ask.offer_id).await?;
        let captor = captor.ok_or_else(not_found)?.workspace_id;
        if captor == asker {
            return refused("Este imóvel é seu.");
        }
        // The numbers first and the whole gate after them: what changes in between makes this request an old one. The
        // other way round, who was taken out in between would keep the number of now.
        let numbers = self.ports.brokers.access_epochs(&[captor, asker]).await?;
        let (Some(&captor_epoch), Some(&asker_epoch)) = (numbers.get(&captor), numbers.get(&asker))
        else {
            return Err(not_found());
        };
        let accesses = &self.ports.accesses;
        let reader_epoch = accesses.open(&entered.reader, ask.offer_id).await?;
        let entered = self.door.enter(actor, ACT).await?;
        let mut seen = self.captors(&entered, &[ask.offer_id]).await?;
        let (offer, captor_broker) = seen.remove(&ask.offer_id).ok_or_else(not_found)?;
        if offer.is_reserved {
            return refused("Imóvel reservado: não recebe pedidos agora.");
        }

        let mut brokers = entered.brokers.iter();
        let own = brokers.find(|broker| broker.workspace_id == asker);
        let own = own.ok_or_else(not_found)?;
        let participant = self.participants.find(asker).await?;
        let participant = participant.ok_or_else(not_found)?;
        let asked_by_member_id = self.member(actor).await?;
        let dead = match self.requests.latest(asker, ask.offer_id).await? {
            Some(live) if live.is_live() => {
                let cause = self.dead(&live).await?;
                cause.map(|cause| (live.id, cause))
            }
            _ => None,
        };

        let now = clock::now();
        let id = Uuid::now_v7();
        let changes = AuditChanges::new()
            .value("code", format!("IM-{:04}", offer.code_number))
            .value("reason", ask.reason.as_str());
        let new = NewRequest {
            action_id: ask.action_id,
            asked_by_member_id,
            dead,
            record: record(actor, AuditAction::Created, id, changes)?,
            request: AddressRequest {
                id,
                offer_id: ask.offer_id,
                property_code: offer.code_number,
                captor_workspace_id: offer.workspace_id,
                asker_workspace_id: Some(asker),
                asker_name: own.professional_name.clone(),
                asker_creci: creci_written(own.creci.state(), own.creci.number(), own.is_company),
                asker_whatsapp: Some(participant.partner_whatsapp),
                reason: ask.reason,
                status: Status::Open,
                asked_at: now,
                expires_at: now + VALID_FOR,
                answered_at: None,
                answered_by_member_id: None,
                released_until: None,
                reader_epoch,
                captor_epoch,
                asker_epoch,
                ended_at: None,
                end_cause: None,
                version: 1,
                opened_on: Vec::new(),
            },
        };
        match self.requests.ask(new).await? {
            Asked::Stored(request) => {
                is_the_same(&request, &ask)?;
                self.sent_one(&entered, *request).await
            }
            Asked::AlreadyLive => refused("Você já tem um pedido para este imóvel."),
            Asked::OnlyFrom(day) => refused(format!(
                "Você pode pedir de novo a partir de {:02}/{:02}/{}.",
                day.day(),
                u8::from(day.month()),
                day.year()
            )),
            Asked::CaptorHasTooMany => refused(format!(
                "{} ainda tem 5 pedidos seus para responder.",
                captor_broker.professional_name
            )),
            Asked::DayIsFull => Err(UseCaseError::DailyLimitReached {
                retry_after: clock::next_business_day_start(now) - now,
            }),
        }
    }
}

/// The key of a form sent again with something else in it is not a repetition.
fn is_the_same(first: &AddressRequest, ask: &Ask) -> Result<(), UseCaseError> {
    if (first.offer_id, first.reason) != (ask.offer_id, ask.reason) {
        return Err(UseCaseError::Conflict("catalogue request".into()));
    }
    Ok(())
}
