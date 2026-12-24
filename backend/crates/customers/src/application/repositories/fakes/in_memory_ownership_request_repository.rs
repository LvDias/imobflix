use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::{
    ListedOwnershipRequest, NewOwnershipRequest, OwnershipAnswer, OwnershipRequestFilter,
    OwnershipRequestRepository, RequestAudit, RequestStep,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{AgencyMember, OwnershipChange, OwnershipRequest, RequestStatus};

pub struct InMemoryOwnershipRequestRepository {
    owner_member_id: Uuid,
    requests: Mutex<Vec<OwnershipRequest>>,
    audits: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryOwnershipRequestRepository {
    pub fn brought_by(owner_member_id: Uuid) -> Self {
        Self {
            owner_member_id,
            requests: Mutex::default(),
            audits: Mutex::default(),
        }
    }

    pub fn asked_by(&self, actor: &Actor) -> Uuid {
        let who = Scope::from(actor).agency_member().unwrap();
        let broker = AgencyMember {
            id: self.owner_member_id,
            is_manager: false,
        };
        let team = [who, broker];
        let change = OwnershipChange::ask(who, Some(broker.id), None, &team).unwrap();
        self.store(Uuid::now_v7(), change, None)
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    fn store(&self, contact_id: Uuid, change: OwnershipChange, reason: Option<String>) -> Uuid {
        let id = Uuid::now_v7();
        self.requests.lock().unwrap().push(OwnershipRequest {
            id,
            contact_id,
            change,
            reason,
            status: RequestStatus::Open,
            created_at: clock::now(),
            answered_at: None,
            answered_by: None,
        });
        id
    }
}

#[async_trait]
impl OwnershipRequestRepository for InMemoryOwnershipRequestRepository {
    async fn open(
        &self,
        scope: Scope,
        _author_id: Uuid,
        request: NewOwnershipRequest<'_>,
        audit: RequestAudit<'_>,
    ) -> Result<Uuid, UseCaseError> {
        let who = scope.agency_member().ok_or(UseCaseError::Forbidden)?;
        let change = OwnershipChange::ask(who, Some(self.owner_member_id), None, request.team)?;
        let event = audit(RequestStep {
            contact_id: request.contact_id,
            change,
            status: RequestStatus::Open,
            is_repeated: false,
        })?;
        self.audits.lock().unwrap().push(event);
        Ok(self.store(request.contact_id, change, request.reason))
    }

    async fn answer(
        &self,
        scope: Scope,
        _author_id: Uuid,
        id: Uuid,
        answer: OwnershipAnswer,
        audit: RequestAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let who = scope.agency_member().ok_or(UseCaseError::Forbidden)?;
        let mut requests = self.requests.lock().unwrap();
        let request = requests
            .iter_mut()
            .find(|request| request.id == id)
            .ok_or(UseCaseError::NotFound("ownership_request"))?;
        if request.status != RequestStatus::Open {
            return Err(UseCaseError::Refused("no longer open".into()));
        }
        if !request.change.can_answer(who) {
            return Err(UseCaseError::Forbidden);
        }
        let status = answer.status();
        request.status = status;
        let event = audit(RequestStep {
            contact_id: request.contact_id,
            change: request.change,
            status,
            is_repeated: false,
        })?;
        self.audits.lock().unwrap().push(event);
        Ok(())
    }

    async fn list(
        &self,
        _scope: Scope,
        _filter: OwnershipRequestFilter,
        _page: PageRequest,
    ) -> Result<(Vec<ListedOwnershipRequest>, u64), UseCaseError> {
        let requests = self.requests.lock().unwrap().clone();
        let total = requests.len() as u64;
        let listed = requests.into_iter().map(|request| ListedOwnershipRequest {
            request,
            contact_name: Some("Cliente".into()),
        });
        Ok((listed.collect(), total))
    }
}
