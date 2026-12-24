use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::{LeadFormRepository, ListedLeadForm};

pub struct ListLeadFormsRequest {
    pub page: PageRequest,
}

pub struct ListLeadFormsResponse {
    pub data: Vec<ListedLeadForm>,
    pub meta: PageMeta,
}

pub struct ListLeadFormsUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
}

impl ListLeadFormsUseCase {
    pub fn new(lead_form_repository: Arc<dyn LeadFormRepository>) -> Self {
        Self {
            lead_form_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListLeadFormsRequest,
    ) -> Result<ListLeadFormsResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let (data, total) = self
            .lead_form_repository
            .list(actor.workspace_id(), request.page)
            .await?;

        Ok(ListLeadFormsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLeadFormRepository;
    use crate::enterprise::entities::LeadForm;
    use crate::test_support::{actor, lead_form_data};

    #[tokio::test]
    async fn only_who_manages_the_workspace_sees_its_forms() {
        let workspace_id = Uuid::now_v7();
        let form = LeadForm::new(workspace_id, lead_form_data()).unwrap();
        let repository = InMemoryLeadFormRepository::default().with(form.clone());
        let use_case = ListLeadFormsUseCase::new(Arc::new(repository));
        let list = async |workspace_id, permission| {
            let page = PageRequest::default();
            let request = ListLeadFormsRequest { page };
            use_case
                .handle(&actor(workspace_id, &[permission]), request)
                .await
        };

        let own = list(workspace_id, "workspace:write").await.unwrap();
        assert_eq!((&own.data[0].form, own.meta.total), (&form, 1));
        let other = list(Uuid::now_v7(), "workspace:write").await.unwrap();
        assert!(other.data.is_empty());
        let broker = list(workspace_id, "customer:write").await;
        assert!(matches!(broker, Err(UseCaseError::Forbidden)));
    }
}
