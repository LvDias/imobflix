use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::contract_template_event;
use crate::application::repositories::traits::ContractTemplateRepository;
use crate::enterprise::entities::ContractTemplate;
use crate::enterprise::value_objects::TemplateKind;

pub struct UpdateContractTemplateRequest {
    pub id: Uuid,
    pub version: i64,
    pub name: String,
    pub kind: TemplateKind,
    pub text: String,
}

pub struct UpdateContractTemplateResponse {
    pub data: ContractTemplate,
}

pub struct UpdateContractTemplateUseCase {
    template_repository: Arc<dyn ContractTemplateRepository>,
}

impl UpdateContractTemplateUseCase {
    pub fn new(template_repository: Arc<dyn ContractTemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateContractTemplateRequest,
    ) -> Result<UpdateContractTemplateResponse, UseCaseError> {
        actor.require("customer:manage")?;

        let before = self.find(actor, request.id).await?;
        let after = before.updated(request.name, request.kind, request.text)?;
        if after.says_the_same_as(&before) {
            return Ok(UpdateContractTemplateResponse { data: before });
        }
        let conflict = || UseCaseError::Conflict("contract_template".into());
        if before.version() != request.version {
            return Err(conflict());
        }
        let audit = contract_template_event(actor, AuditAction::Updated, Some(&before), &after)?;
        let saved = self
            .template_repository
            .update(actor.into(), &after, audit)
            .await;
        if let Err(UseCaseError::Conflict(_)) = saved {
            let now = self.find(actor, request.id).await?;
            if !now.says_the_same_as(&after) {
                return Err(conflict());
            }
            return Ok(UpdateContractTemplateResponse { data: now });
        }
        saved?;

        Ok(UpdateContractTemplateResponse { data: after })
    }

    async fn find(&self, actor: &Actor, id: Uuid) -> Result<ContractTemplate, UseCaseError> {
        self.template_repository
            .find(actor.workspace_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_template"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContractTemplateRepository;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn an_old_version_is_refused_unless_it_repeats_what_is_saved() {
        let workspace_id = Uuid::now_v7();
        let template = ContractTemplate::new(
            "Venda".into(),
            TemplateKind::Contract,
            "Texto reservado".into(),
        )
        .ok()
        .unwrap();
        let repository =
            Arc::new(InMemoryContractTemplateRepository::default().with(workspace_id, &template));
        let use_case = UpdateContractTemplateUseCase::new(repository.clone());
        let update = async |who: &Actor, version: i64, text: &str| {
            let request = UpdateContractTemplateRequest {
                id: template.id(),
                version,
                name: "Venda".into(),
                kind: TemplateKind::Contract,
                text: text.into(),
            };
            use_case
                .handle(who, request)
                .await
                .map(|response| (response.data.version(), response.data.text().to_string()))
                .map_err(|error| error.status().as_u16())
        };
        let owner = actor(workspace_id, &["customer:manage"]);

        assert_eq!(update(&owner, 1, "Novo").await, Ok((2, "Novo".into())));
        assert_eq!(update(&owner, 1, "Novo").await, Ok((2, "Novo".into())));
        assert_eq!(update(&owner, 1, "De outra pessoa").await, Err(409));
        assert_eq!(update(&owner, 2, "").await, Err(422));
        assert_eq!(update(&broker(workspace_id), 2, "Meu").await, Err(403));
        let stranger = actor(Uuid::now_v7(), &["customer:manage"]);
        assert_eq!(update(&stranger, 2, "Meu").await, Err(404));

        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(
            audits[0].payload["changes"],
            json!({ "kind": "contract", "text": { "changed": true } })
        );
    }
}
