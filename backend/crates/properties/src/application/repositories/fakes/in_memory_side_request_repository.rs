use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use super::InMemoryPropertyRepository;
use super::in_memory_property_repository::paged;
use crate::application::repositories::traits::{
    HistoryEvent, ListedSideRequest, NO_LONGER_OPEN, PropertyChange, SideRequestFilter,
    SideRequestRepository,
};
use crate::application::scope::SeenBy;
use crate::enterprise::entities::{PropertyRecord, SideRequest};
use crate::enterprise::value_objects::{Section, SideRequestStatus};

/// What needs the customers is only in the tests of Postgres.
pub struct InMemorySideRequestRepository {
    properties: Arc<InMemoryPropertyRepository>,
    requests: Mutex<Vec<SideRequest>>,
}

impl InMemorySideRequestRepository {
    pub fn new(properties: Arc<InMemoryPropertyRepository>) -> Self {
        Self {
            properties,
            requests: Mutex::default(),
        }
    }

    fn answer(
        &self,
        actor: &Actor,
        id: Uuid,
        status: SideRequestStatus,
    ) -> Result<(), UseCaseError> {
        let mut requests = self.requests.lock().unwrap();
        let request = requests
            .iter_mut()
            .find(|one| one.id == id && one.status == SideRequestStatus::Open)
            .ok_or_else(|| UseCaseError::Refused(NO_LONGER_OPEN.into()))?;
        request.status = status;
        request.answered_at = Some(clock::now());
        request.answered_by = actor.agency_member_id();
        Ok(())
    }

    fn listed(&self, seen: Option<SeenBy>, workspace_id: Uuid) -> Vec<ListedSideRequest> {
        let known = |row: &super::in_memory_property_repository::Row| {
            let property = &row.stored.property;
            let record = property.record();
            Some((record.id, property.code(), property.data().title()))
        };
        let properties = match seen {
            Some(seen) => self.properties.read_seen(seen, false, known),
            None => self.properties.read(workspace_id, false, known),
        };
        let requests = self.requests.lock().unwrap();
        let listed = requests.iter().rev().filter_map(|request| {
            let of = |(id, _, _): &&(Uuid, String, String)| *id == request.property_id;
            let (_, code, title) = properties.iter().find(of)?;
            Some(ListedSideRequest {
                request: request.clone(),
                code: code.clone(),
                title: title.clone(),
            })
        });
        listed.collect()
    }
}

#[async_trait]
impl SideRequestRepository for InMemorySideRequestRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ListedSideRequest>, UseCaseError> {
        let mut listed = self.listed(None, workspace_id);
        listed.retain(|one| one.request.id == id && one.request.property_id == property_id);
        Ok(listed.pop())
    }

    async fn list(
        &self,
        seen: SeenBy,
        filter: SideRequestFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListedSideRequest>, u64), UseCaseError> {
        let mut listed = self.listed(Some(seen), seen.workspace_id);
        listed.retain(|one| {
            let request = &one.request;
            let is_open = request.status == SideRequestStatus::Open;
            filter
                .property_id
                .is_none_or(|id| id == request.property_id)
                && filter.status.is_none_or(|status| status == request.status)
                && filter
                    .answerable_by
                    .is_none_or(|who| is_open && request.change.can_answer(who))
        });
        listed.sort_by_key(|one| one.request.status != SideRequestStatus::Open);
        Ok(paged(listed, page))
    }

    async fn open(
        &self,
        _: &Actor,
        _: &PropertyRecord,
        request: &SideRequest,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.requests.lock().unwrap().push(request.clone());
        self.properties.publish(audit);
        Ok(())
    }

    async fn accept(
        &self,
        actor: &Actor,
        request: &SideRequest,
        change: PropertyChange,
    ) -> Result<(), UseCaseError> {
        self.answer(actor, request.id, SideRequestStatus::Accepted)?;
        let event = HistoryEvent::Updated(vec![Section::Side]);
        let PropertyChange { before, after, .. } = change;
        let member_id = change.member_id;
        self.properties
            .change(&before, after, event, member_id, |_| {})?;
        self.properties.publish(change.audit);
        Ok(())
    }

    async fn close(
        &self,
        actor: &Actor,
        _: &PropertyRecord,
        request: &SideRequest,
        status: SideRequestStatus,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.answer(actor, request.id, status)?;
        self.properties.publish(audit);
        Ok(())
    }
}
