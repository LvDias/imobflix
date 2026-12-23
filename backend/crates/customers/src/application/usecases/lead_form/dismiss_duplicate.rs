use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::duplicate_dismissed;
use crate::application::repositories::traits::SiteLeadRepository;

pub struct DismissDuplicateRequest {
    pub deal_id: Uuid,
}

pub struct DismissDuplicateUseCase {
    site_lead_repository: Arc<dyn SiteLeadRepository>,
}

impl DismissDuplicateUseCase {
    pub fn new(site_lead_repository: Arc<dyn SiteLeadRepository>) -> Self {
        Self {
            site_lead_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DismissDuplicateRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;

        let event = duplicate_dismissed(actor, request.deal_id)?;
        self.site_lead_repository
            .dismiss_duplicate(actor.workspace_id(), request.deal_id, &event)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemorySiteLeadRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn whoever_writes_customers_dismisses_the_mark() {
        let repository = Arc::new(InMemorySiteLeadRepository::default());
        let use_case = DismissDuplicateUseCase::new(repository.clone());
        let [workspace_id, deal_id] = [Uuid::now_v7(), Uuid::now_v7()];
        let dismiss = async |permission| {
            let request = DismissDuplicateRequest { deal_id };
            use_case
                .handle(&actor(workspace_id, &[permission]), request)
                .await
        };

        let reader = dismiss("customer:read").await;
        assert!(matches!(reader, Err(UseCaseError::Forbidden)));
        assert!(repository.dismissed().is_empty());
        dismiss("customer:write").await.unwrap();
        assert_eq!(repository.dismissed(), [(workspace_id, deal_id)]);
    }
}
