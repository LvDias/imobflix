use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ContractTemplateRepository;
use crate::enterprise::entities::ContractTemplate;

pub struct GetContractTemplateRequest {
    pub id: Uuid,
}

pub struct GetContractTemplateResponse {
    pub data: ContractTemplate,
}

pub struct GetContractTemplateUseCase {
    template_repository: Arc<dyn ContractTemplateRepository>,
}

impl GetContractTemplateUseCase {
    pub fn new(template_repository: Arc<dyn ContractTemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetContractTemplateRequest,
    ) -> Result<GetContractTemplateResponse, UseCaseError> {
        actor.require("customer:read")?;

        let data = self
            .template_repository
            .find(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_template"))?;

        Ok(GetContractTemplateResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryContractTemplateRepository;
    use crate::enterprise::value_objects::TemplateKind;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn the_text_is_read_only_in_its_account_and_by_who_reads_customers() {
        let workspace_id = Uuid::now_v7();
        let template =
            ContractTemplate::new("Venda".into(), TemplateKind::Contract, "{valor}".into())
                .ok()
                .unwrap();
        let repository =
            InMemoryContractTemplateRepository::default().with(workspace_id, &template);
        let use_case = GetContractTemplateUseCase::new(Arc::new(repository));
        let get = async |who: &Actor| {
            use_case
                .handle(who, GetContractTemplateRequest { id: template.id() })
                .await
                .map(|response| response.data.text().to_string())
                .map_err(|error| error.status().as_u16())
        };

        assert_eq!(get(&broker(workspace_id)).await, Ok("{valor}".into()));
        assert_eq!(get(&broker(Uuid::now_v7())).await, Err(404));
        let finance = actor(workspace_id, &["finance:access"]);
        assert_eq!(get(&finance).await, Err(403));
    }
}
