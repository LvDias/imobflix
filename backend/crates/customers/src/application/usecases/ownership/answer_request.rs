use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::ownership_request_event;
use crate::application::repositories::traits::OwnershipRequestRepository;
use crate::enterprise::entities::RequestStatus;

pub struct AnswerOwnershipRequest {
    pub id: Uuid,
    pub status: RequestStatus,
}

pub struct AnswerOwnershipUseCase {
    requests: Arc<dyn OwnershipRequestRepository>,
}

impl AnswerOwnershipUseCase {
    pub fn new(requests: Arc<dyn OwnershipRequestRepository>) -> Self {
        Self { requests }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AnswerOwnershipRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;
        actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let AnswerOwnershipRequest { id, status } = request;
        let audit = |step| ownership_request_event(actor, step);
        self.requests
            .answer(actor.into(), actor.user_id(), id, status, &audit)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryOwnershipRequestRepository;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn only_in_an_agency_with_the_permission_to_write_and_once() {
        let workspace_id = Uuid::now_v7();
        let bia = broker(workspace_id);
        let ana = actor(workspace_id, &["customer:write"]).in_agency(Uuid::now_v7());
        let requests =
            InMemoryOwnershipRequestRepository::brought_by(bia.agency_member_id().unwrap());
        let id = requests.asked_by(&ana);
        let requests = Arc::new(requests);
        let use_case = AnswerOwnershipUseCase::new(requests.clone());
        let individual = actor(workspace_id, &["customer:write"]);
        let reader = actor(workspace_id, &[]).in_agency(Uuid::now_v7());
        let accept = |id| AnswerOwnershipRequest {
            id,
            status: RequestStatus::Accepted,
        };
        for (who, id, status) in [
            (&individual, id, 403),
            (&reader, id, 403),
            (&ana, id, 403),
            (&bia, Uuid::now_v7(), 404),
        ] {
            let refused = use_case.handle(who, accept(id)).await.unwrap_err();
            assert_eq!(refused.status(), status);
        }
        use_case.handle(&bia, accept(id)).await.unwrap();
        let again = use_case.handle(&bia, accept(id)).await.unwrap_err();
        assert_eq!(again.status(), 409);
        let [audit] = requests.audits().try_into().unwrap();
        assert_eq!(audit.payload["changes"]["ownership_request"], "accepted");
    }
}
