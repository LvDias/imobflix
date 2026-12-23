use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::authorize;
use crate::application::repositories::traits::{PrivacyRepository, RemovedContact};
use crate::enterprise::value_objects::text::{self, TITLE};

pub struct ListRemovedContactsRequest {
    pub text: Option<String>,
    pub page: PageRequest,
}

pub struct ListRemovedContactsResponse {
    pub data: Vec<RemovedContact>,
    pub meta: PageMeta,
}

pub struct ListRemovedContactsUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl ListRemovedContactsUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRemovedContactsRequest,
    ) -> Result<ListRemovedContactsResponse, UseCaseError> {
        authorize(actor)?;

        let text = text::line("text", request.text, TITLE)?;
        let (data, total) = self
            .privacy_repository
            .list_removed(actor.into(), text.as_deref(), request.page)
            .await?;

        Ok(ListRemovedContactsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{Channel, clock};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_can_erase_lists_them_and_only_on_the_web() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = Arc::new(InMemoryPrivacyRepository::default().with(&contact));
        let use_case = ListRemovedContactsUseCase::new(repository);
        let list = async |actor: Actor, text: Option<&str>| {
            let request = ListRemovedContactsRequest {
                text: text.map(Into::into),
                page: PageRequest::new(None, None).unwrap(),
            };
            let listed = use_case.handle(&actor, request).await;
            listed
                .map(|response| response.meta.total)
                .map_err(|error| error.status().as_u16())
        };

        let manager = || actor(workspace_id, &["customer:manage"]);
        assert_eq!(list(manager(), None).await, Ok(1));
        assert_eq!(list(manager(), Some(" ")).await, Ok(1));
        assert_eq!(list(manager(), Some("ninguém")).await, Ok(0));
        let writer = actor(workspace_id, &["customer:read", "customer:write"]);
        assert_eq!(list(writer, None).await, Err(403));
        let elsewhere = actor(Uuid::now_v7(), &["customer:manage"]);
        assert_eq!(list(elsewhere, None).await, Ok(0));
        let permissions = vec!["customer:manage".to_string()];
        let token = Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Mcp);
        assert_eq!(list(token, None).await, Err(403));
    }
}
