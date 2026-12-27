use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::contract_template_event;
use crate::application::repositories::traits::ContractTemplateRepository;
use crate::enterprise::entities::ContractTemplate;

pub struct RemoveContractTemplateRequest {
    pub id: Uuid,
}

pub struct RemoveContractTemplateResponse {
    pub data: ContractTemplate,
}

pub struct RemoveContractTemplateUseCase {
    template_repository: Arc<dyn ContractTemplateRepository>,
}

impl RemoveContractTemplateUseCase {
    pub fn new(template_repository: Arc<dyn ContractTemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContractTemplateRequest,
    ) -> Result<RemoveContractTemplateResponse, UseCaseError> {
        actor.require("customer:manage")?;

        let data = self
            .template_repository
            .find(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_template"))?;
        let audit = contract_template_event(actor, AuditAction::Deleted, Some(&data), &data)?;
        self.template_repository
            .remove(actor.into(), data.id(), audit)
            .await?;

        Ok(RemoveContractTemplateResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContractTemplateRepository;
    use crate::enterprise::value_objects::TemplateKind;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn a_template_leaves_once_and_only_by_who_manages_its_account() {
        let workspace_id = Uuid::now_v7();
        let template =
            ContractTemplate::new("Venda".into(), TemplateKind::Contract, "Texto".into())
                .ok()
                .unwrap();
        let repository =
            Arc::new(InMemoryContractTemplateRepository::default().with(workspace_id, &template));
        let use_case = RemoveContractTemplateUseCase::new(repository.clone());
        let remove = async |who: &Actor| {
            use_case
                .handle(who, RemoveContractTemplateRequest { id: template.id() })
                .await
                .map(|_| ())
                .map_err(|error| error.status().as_u16())
        };

        assert_eq!(remove(&broker(workspace_id)).await, Err(403));
        let stranger = actor(Uuid::now_v7(), &["customer:manage"]);
        assert_eq!(remove(&stranger).await, Err(404));
        let owner = actor(workspace_id, &["customer:manage"]);
        assert_eq!(remove(&owner).await, Ok(()));
        assert_eq!(remove(&owner).await, Err(404));
        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].payload["changes"], json!({ "kind": "contract" }));
    }
}
