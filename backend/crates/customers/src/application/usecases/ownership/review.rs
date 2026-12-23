use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::authorize_agency_manager;
use crate::application::audit::ownership_reviewed;
use crate::application::repositories::traits::OwnershipRepository;

pub struct ReviewOwnershipRequest {
    pub id: Uuid,
    pub as_repeated: bool,
}

pub struct ReviewOwnershipUseCase {
    ownership_repository: Arc<dyn OwnershipRepository>,
}

impl ReviewOwnershipUseCase {
    pub fn new(ownership_repository: Arc<dyn OwnershipRepository>) -> Self {
        Self {
            ownership_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReviewOwnershipRequest,
    ) -> Result<(), UseCaseError> {
        authorize_agency_manager(actor)?;
        actor.require("customer:write")?;
        let audit = ownership_reviewed(actor, request.id, request.as_repeated)?;
        self.ownership_repository
            .review(actor.into(), request.id, request.as_repeated, audit)
            .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::fakes::InMemoryOwnershipRepository;
    use crate::application::repositories::traits::OwnershipReview;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn only_who_runs_an_agency_reviews_and_it_is_audited() {
        let workspace_id = Uuid::now_v7();
        let id = Uuid::now_v7();
        let repository = Arc::new(InMemoryOwnershipRepository::default().awaiting(
            OwnershipReview {
                contact_id: id,
                name: "Cliente".into(),
                owner_member_id: Uuid::now_v7(),
                registered_at: clock::now(),
                older_contact_id: None,
            },
        ));
        let use_case = ReviewOwnershipUseCase::new(repository.clone());
        let individual = actor(workspace_id, &["customer:write"]);
        let manager = individual.clone().in_agency(Uuid::now_v7());
        let reader = actor(workspace_id, &[]).in_agency(Uuid::now_v7());
        let request = |id| ReviewOwnershipRequest {
            id,
            as_repeated: true,
        };
        for (who, id, status) in [
            (&broker(workspace_id), id, 403),
            (&individual, id, 403),
            (&reader, id, 403),
            (&manager, Uuid::now_v7(), 404),
        ] {
            let refused = use_case.handle(who, request(id)).await.unwrap_err();
            assert_eq!(refused.status(), status);
        }
        use_case.handle(&manager, request(id)).await.unwrap();
        let [audit] = repository.audits().try_into().unwrap();
        assert_eq!(
            audit.payload["changes"],
            json!({ "ownership_reviewed_as_repeated": true })
        );
    }
}
