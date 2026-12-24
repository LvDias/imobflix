use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::authorize_agency_manager;
use crate::application::repositories::traits::{OwnershipRepository, OwnershipReview};

pub struct ListOwnershipReviewsResponse {
    pub data: Vec<OwnershipReview>,
    pub meta: PageMeta,
}

pub struct ListOwnershipReviewsUseCase {
    ownership_repository: Arc<dyn OwnershipRepository>,
}

impl ListOwnershipReviewsUseCase {
    pub fn new(ownership_repository: Arc<dyn OwnershipRepository>) -> Self {
        Self {
            ownership_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        owner_member_id: Option<Uuid>,
        page: PageRequest,
    ) -> Result<ListOwnershipReviewsResponse, UseCaseError> {
        authorize_agency_manager(actor)?;
        let (data, total) = self
            .ownership_repository
            .list_reviews(actor.into(), owner_member_id, page)
            .await?;

        Ok(ListOwnershipReviewsResponse {
            data,
            meta: page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryOwnershipRepository;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn only_who_runs_an_agency_sees_the_list() {
        let workspace_id = Uuid::now_v7();
        let repository = Arc::new(InMemoryOwnershipRepository::default());
        let use_case = ListOwnershipReviewsUseCase::new(repository);
        let individual = actor(workspace_id, &[]);
        let manager = individual.clone().in_agency(Uuid::now_v7());
        for (who, is_allowed) in [
            (&broker(workspace_id), false),
            (&individual, false),
            (&manager, true),
        ] {
            let listed = use_case.handle(who, None, PageRequest::default()).await;
            assert_eq!(listed.is_ok(), is_allowed);
        }
    }
}
