use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::contract_template_event;
use crate::application::repositories::traits::ContractTemplateRepository;
use crate::enterprise::entities::ContractTemplate;
use crate::enterprise::value_objects::TemplateKind;

pub struct RegisterContractTemplateRequest {
    pub action_id: Uuid,
    pub name: String,
    pub kind: TemplateKind,
    pub text: String,
}

pub struct RegisterContractTemplateResponse {
    pub data: ContractTemplate,
}

pub struct RegisterContractTemplateUseCase {
    template_repository: Arc<dyn ContractTemplateRepository>,
}

impl RegisterContractTemplateUseCase {
    pub fn new(template_repository: Arc<dyn ContractTemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterContractTemplateRequest,
    ) -> Result<RegisterContractTemplateResponse, UseCaseError> {
        actor.require("customer:manage")?;

        let template = ContractTemplate::new(request.name, request.kind, request.text)?;
        let audit = contract_template_event(actor, AuditAction::Created, None, &template)?;
        let data = self
            .template_repository
            .register(actor.into(), &template, request.action_id, audit)
            .await?;

        Ok(RegisterContractTemplateResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContractTemplateRepository;
    use crate::enterprise::entities::MAX_TEMPLATES;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn a_repeated_request_answers_the_first_and_the_audit_has_no_text() {
        let repository = Arc::new(InMemoryContractTemplateRepository::default());
        let use_case = RegisterContractTemplateUseCase::new(repository.clone());
        let owner = actor(Uuid::now_v7(), &["customer:manage"]);
        let register = async |who: &Actor, action_id: Uuid| {
            let request = RegisterContractTemplateRequest {
                action_id,
                name: "Venda reservada".into(),
                kind: TemplateKind::Contract,
                text: "Texto reservado".into(),
            };
            use_case
                .handle(who, request)
                .await
                .map(|response| response.data.id())
                .map_err(|error| error.status().as_u16())
        };

        let first = Uuid::now_v7();
        let id = register(&owner, first).await;
        assert!(id.is_ok());
        assert_eq!(register(&owner, first).await, id);
        assert_eq!(repository.audits().len(), 1);
        let audit = &repository.audits()[0].payload;
        assert_eq!(audit["entity"], "contract_template");
        assert_eq!(
            audit["changes"],
            json!({ "kind": "contract", "name": { "changed": true }, "text": { "changed": true } })
        );

        assert_eq!(
            register(&broker(owner.workspace_id()), first).await,
            Err(403)
        );
        for _ in 1..MAX_TEMPLATES {
            assert!(register(&owner, Uuid::now_v7()).await.is_ok());
        }
        assert_eq!(register(&owner, Uuid::now_v7()).await, Err(422));
        assert_eq!(register(&owner, first).await, id);
    }
}
