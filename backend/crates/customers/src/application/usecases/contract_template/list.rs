use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::{ContractTemplateRepository, ListedTemplate};

pub struct ListContractTemplatesRequest;

pub struct ListContractTemplatesResponse {
    pub data: Vec<ListedTemplate>,
}

pub struct ListContractTemplatesUseCase {
    template_repository: Arc<dyn ContractTemplateRepository>,
}

impl ListContractTemplatesUseCase {
    pub fn new(template_repository: Arc<dyn ContractTemplateRepository>) -> Self {
        Self {
            template_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListContractTemplatesRequest,
    ) -> Result<ListContractTemplatesResponse, UseCaseError> {
        actor.require("customer:read")?;

        let data = self.template_repository.list(actor.workspace_id()).await?;

        Ok(ListContractTemplatesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContractTemplateRepository;
    use crate::enterprise::entities::ContractTemplate;
    use crate::enterprise::value_objects::TemplateKind;
    use crate::test_support::{actor, broker};

    #[tokio::test]
    async fn whoever_reads_customers_sees_the_ones_of_the_account_by_name() {
        let workspace_id = Uuid::now_v7();
        let template = |name: &str| {
            ContractTemplate::new(name.into(), TemplateKind::Contract, "Texto".into())
                .ok()
                .unwrap()
        };
        let repository = InMemoryContractTemplateRepository::default()
            .with(workspace_id, &template("Venda"))
            .with(workspace_id, &template("aluguel"))
            .with(Uuid::now_v7(), &template("De outra conta"));
        let use_case = ListContractTemplatesUseCase::new(Arc::new(repository));

        let listed = use_case
            .handle(&broker(workspace_id), ListContractTemplatesRequest)
            .await;
        let listed = listed.ok().unwrap().data;
        let names: Vec<_> = listed.iter().map(|listed| listed.name.as_str()).collect();
        assert_eq!(names, ["aluguel", "Venda"]);

        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case
            .handle(&finance, ListContractTemplatesRequest)
            .await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
