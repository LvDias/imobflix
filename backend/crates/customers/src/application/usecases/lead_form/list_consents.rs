use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{ContactConsent, SiteLeadRepository};

pub struct ListConsentsRequest {
    pub contact_id: Uuid,
    pub page: PageRequest,
}

pub struct ListConsentsResponse {
    pub data: Vec<ContactConsent>,
    pub meta: PageMeta,
}

pub struct ListConsentsUseCase {
    site_lead_repository: Arc<dyn SiteLeadRepository>,
}

impl ListConsentsUseCase {
    pub fn new(site_lead_repository: Arc<dyn SiteLeadRepository>) -> Self {
        Self {
            site_lead_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListConsentsRequest,
    ) -> Result<ListConsentsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let (data, total) = self
            .site_lead_repository
            .list_consents(actor.workspace_id(), request.contact_id, request.page)
            .await?;

        Ok(ListConsentsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemorySiteLeadRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn consents_need_permission_to_read_customers() {
        let repository = Arc::new(InMemorySiteLeadRepository::default());
        let use_case = ListConsentsUseCase::new(repository);
        let list = async |permission| {
            let request = ListConsentsRequest {
                contact_id: Uuid::now_v7(),
                page: PageRequest::default(),
            };
            use_case
                .handle(&actor(Uuid::now_v7(), &[permission]), request)
                .await
        };

        assert_eq!(list("customer:read").await.unwrap().meta.total, 0);
        let finance = list("finance:access").await;
        assert!(matches!(finance, Err(UseCaseError::Forbidden)));
    }
}
