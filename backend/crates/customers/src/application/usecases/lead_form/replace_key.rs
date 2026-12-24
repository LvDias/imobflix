use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::lead_form_event;
use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::LeadForm;

pub struct ReplaceLeadFormKeyRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct ReplaceLeadFormKeyResponse {
    pub data: LeadForm,
}

pub struct ReplaceLeadFormKeyUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
}

impl ReplaceLeadFormKeyUseCase {
    pub fn new(lead_form_repository: Arc<dyn LeadFormRepository>) -> Self {
        Self {
            lead_form_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReplaceLeadFormKeyRequest,
    ) -> Result<ReplaceLeadFormKeyResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let before = self
            .lead_form_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("lead_form"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("lead_form".into()));
        }
        let after = before.with_new_key();
        let event = lead_form_event(actor, AuditAction::Updated, Some(&before), &after)?;
        self.lead_form_repository
            .update(actor.into(), &before, &after, &event)
            .await?;

        Ok(ReplaceLeadFormKeyResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryLeadFormRepository;
    use crate::test_support::{actor, lead_form_data};

    #[tokio::test]
    async fn the_old_key_stops_at_once_and_a_double_click_replaces_it_only_once() {
        let workspace_id = Uuid::now_v7();
        let form = LeadForm::new(workspace_id, lead_form_data()).unwrap();
        let repository = Arc::new(InMemoryLeadFormRepository::default().with(form.clone()));
        let use_case = ReplaceLeadFormKeyUseCase::new(repository.clone());
        let replace = async |workspace_id, permission| {
            let request = ReplaceLeadFormKeyRequest {
                id: form.id(),
                version: 1,
            };
            use_case
                .handle(&actor(workspace_id, &[permission]), request)
                .await
        };

        let denied = replace(workspace_id, "customer:write").await;
        assert!(matches!(denied, Err(UseCaseError::Forbidden)));
        let foreign = replace(Uuid::now_v7(), "workspace:write").await;
        assert!(matches!(foreign, Err(UseCaseError::NotFound(_))));
        let after = replace(workspace_id, "workspace:write").await.unwrap().data;
        let again = replace(workspace_id, "workspace:write").await;
        assert!(matches!(again, Err(UseCaseError::Conflict(_))));

        assert_eq!(repository.find_by_key(form.key()).await.unwrap(), None);
        let found = repository.find_by_key(after.key()).await.unwrap();
        assert_eq!(found, Some(after));
    }
}
