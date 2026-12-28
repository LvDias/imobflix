use std::collections::BTreeMap;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use super::{AddressRequests, SentRequest};
use crate::application::door::{ACT, Entered};
use crate::application::ports::OwnProperty;
use crate::application::repositories::traits::{Party, Situation};
use crate::enterprise::entities::AddressRequest;

const LINES: usize = 5;

/// What the captor may read.
pub struct ReceivedRequest {
    pub request: AddressRequest,
    /// `None`: it was removed or erased.
    pub property: Option<OwnProperty>,
    /// `None` when the account only ever had one person.
    pub answered_by: Option<String>,
}

pub struct SentPage {
    pub items: Vec<SentRequest>,
    pub meta: PageMeta,
}

pub struct ReceivedPage {
    pub items: Vec<ReceivedRequest>,
    pub meta: PageMeta,
    pub waiting: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewsKind {
    Asked,
    Released,
}

pub struct News {
    pub kind: NewsKind,
    pub request_id: Uuid,
    pub code_number: i32,
    /// Of the other side.
    pub professional_name: String,
}

pub struct Notices {
    pub offers_to_confirm: u32,
    pub waiting_requests: u64,
    pub lines: Vec<News>,
}

fn ids(requests: &[AddressRequest]) -> Vec<Uuid> {
    requests.iter().map(|request| request.id).collect()
}

impl AddressRequests {
    pub async fn list_sent(
        &self,
        actor: &Actor,
        query: Result<(Option<Situation>, PageRequest), UseCaseError>,
    ) -> Result<SentPage, UseCaseError> {
        let entered = self.door.enter(actor, ACT).await?;
        let (situation, page) = query?;
        let party = Party::Asker(actor.workspace_id());
        let now = clock::now();
        let (requests, total) = self.requests.list(party, situation, page, now).await?;
        self.requests.mark_seen(party, &ids(&requests), now).await?;
        Ok(SentPage {
            items: self.sent(&entered, requests).await?,
            meta: page.meta(total),
        })
    }

    pub async fn list_received(
        &self,
        actor: &Actor,
        query: Result<(Option<Situation>, PageRequest), UseCaseError>,
    ) -> Result<ReceivedPage, UseCaseError> {
        self.door.enter(actor, ACT).await?;
        let (situation, page) = query?;
        let party = Party::Captor(actor.workspace_id());
        let now = clock::now();
        let (requests, total) = self.requests.list(party, situation, page, now).await?;
        let waiting = self.requests.waiting(actor.workspace_id(), now).await?;
        self.requests.mark_seen(party, &ids(&requests), now).await?;
        Ok(ReceivedPage {
            items: self.received(actor, requests).await?,
            meta: page.meta(total),
            waiting,
        })
    }

    /// The last one of this account about this offer, for the page of the offer.
    pub async fn latest(
        &self,
        entered: &Entered,
        offer_id: Uuid,
    ) -> Result<Option<SentRequest>, UseCaseError> {
        let asker = entered.reader.workspace_id();
        match self.requests.latest(asker, offer_id).await? {
            Some(request) => self.sent_one(entered, request).await.map(Some),
            None => Ok(None),
        }
    }

    pub(super) async fn received_one(
        &self,
        actor: &Actor,
        request: AddressRequest,
    ) -> Result<ReceivedRequest, UseCaseError> {
        let mut received = self.received(actor, vec![request]).await?;
        let lost = || UseCaseError::Internal("the request received was lost".into());
        received.pop().ok_or_else(lost)
    }

    async fn received(
        &self,
        actor: &Actor,
        mut requests: Vec<AddressRequest>,
    ) -> Result<Vec<ReceivedRequest>, UseCaseError> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let same = self.with_numbers_of_now(&requests).await?;
        for request in &mut requests {
            if !same.contains(&request.id) {
                request.asker_whatsapp = None;
            }
        }
        let codes: Vec<i32> = requests
            .iter()
            .map(|request| request.property_code)
            .collect();
        let properties = self.ports.desk.properties_of_codes(actor, &codes).await?;
        let properties: BTreeMap<i32, OwnProperty> = properties
            .into_iter()
            .map(|property| (property.code_number, property))
            .collect();
        let names = &self
            .ports
            .brokers
            .member_names(actor.workspace_id())
            .await?;
        let now = clock::now();
        let received = requests.into_iter().map(|request| ReceivedRequest {
            property: properties.get(&request.property_code).cloned(),
            answered_by: request
                .answered_by_member_id
                .and_then(|member_id| names.get(&member_id).cloned()),
            request: request.at(now),
        });
        Ok(received.collect())
    }

    pub async fn notices(&self, actor: &Actor) -> Result<Notices, UseCaseError> {
        let entered = self.door.enter(actor, ACT).await?;
        let own = actor.workspace_id();
        let now = clock::now();
        let mut lines = Vec::new();
        for request in self.requests.unseen(Party::Captor(own), now).await? {
            let news = News {
                kind: NewsKind::Asked,
                request_id: request.id,
                code_number: request.property_code,
                professional_name: request.asker_name,
            };
            lines.push((request.asked_at, news));
        }
        let released = self.requests.unseen(Party::Asker(own), now).await?;
        let offer_ids: Vec<_> = released.iter().map(|request| request.offer_id).collect();
        let mut captors = self.captors(&entered, &offer_ids).await?;
        for request in released {
            // An offer that this account does not see now says nothing of its captor.
            let Some((_, broker)) = captors.remove(&request.offer_id) else {
                continue;
            };
            let news = News {
                kind: NewsKind::Released,
                request_id: request.id,
                code_number: request.property_code,
                professional_name: broker.professional_name,
            };
            lines.push((request.answered_at.unwrap_or(request.asked_at), news));
        }
        lines.sort_by_key(|(at, _)| *at);
        lines.truncate(LINES);
        Ok(Notices {
            offers_to_confirm: self.ports.desk.to_confirm(actor).await?,
            waiting_requests: self.requests.waiting(own, now).await?,
            lines: lines.into_iter().map(|(_, news)| news).collect(),
        })
    }
}
