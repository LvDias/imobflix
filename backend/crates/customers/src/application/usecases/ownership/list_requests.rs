use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::{
    ListedOwnershipRequest, OwnershipRequestRepository,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::RequestStatus;

pub struct OwnershipRequestView {
    pub listed: ListedOwnershipRequest,
    pub can_answer: bool,
    pub can_cancel: bool,
}

pub struct ListOwnershipRequestsResponse {
    pub data: Vec<OwnershipRequestView>,
    pub meta: PageMeta,
}

pub struct ListOwnershipRequestsUseCase {
    requests: Arc<dyn OwnershipRequestRepository>,
}

impl ListOwnershipRequestsUseCase {
    pub fn new(requests: Arc<dyn OwnershipRequestRepository>) -> Self {
        Self { requests }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        status: Option<RequestStatus>,
        page: PageRequest,
    ) -> Result<ListOwnershipRequestsResponse, UseCaseError> {
        actor.require("customer:read")?;
        let scope = Scope::from(actor);
        let who = scope.agency_member().ok_or(UseCaseError::Forbidden)?;
        let writes = actor.require("customer:write").is_ok();
        let (listed, total) = self.requests.list(scope, status, page).await?;
        let data = listed
            .into_iter()
            .map(|listed| {
                let change = listed.request.change;
                let is_open = writes && listed.request.status == RequestStatus::Open;
                OwnershipRequestView {
                    can_answer: is_open && change.can_answer(who),
                    can_cancel: is_open && change.can_cancel(who),
                    listed,
                }
            })
            .collect();

        Ok(ListOwnershipRequestsResponse {
            data,
            meta: page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryOwnershipRequestRepository;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn each_side_is_told_only_what_it_can_do() {
        let workspace_id = Uuid::now_v7();
        let bia = broker(workspace_id);
        let ana = actor(workspace_id, &["customer:read", "customer:write"]);
        let individual = ana.clone();
        let ana = ana.in_agency(Uuid::now_v7());
        let requests =
            InMemoryOwnershipRequestRepository::brought_by(bia.agency_member_id().unwrap());
        requests.asked_by(&ana);
        let use_case = ListOwnershipRequestsUseCase::new(Arc::new(requests));
        let page = PageRequest::default();

        let refused = use_case.handle(&individual, None, page).await;
        assert_eq!(refused.err().unwrap().status(), 403);
        for (who, can_answer, can_cancel) in [(&bia, true, false), (&ana, false, true)] {
            let listed = use_case.handle(who, None, page).await.unwrap().data;
            assert_eq!(
                (listed[0].can_answer, listed[0].can_cancel),
                (can_answer, can_cancel)
            );
        }
    }
}
