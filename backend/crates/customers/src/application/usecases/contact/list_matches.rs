use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::{ContactMatch, ContactRepository};
use crate::enterprise::value_objects::text::{self, SHORT};
use crate::enterprise::value_objects::{Email, WhatsApp};

pub struct ListContactMatchesRequest {
    pub name: String,
    pub whatsapp: WhatsApp,
    pub email: Option<Email>,
}

pub struct ListContactMatchesResponse {
    pub data: Vec<ContactMatch>,
}

pub struct ListContactMatchesUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl ListContactMatchesUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListContactMatchesRequest,
    ) -> Result<ListContactMatchesResponse, UseCaseError> {
        actor.require("customer:read")?;

        let name = text::required("name", request.name, SHORT, "Informe o nome.")?;
        let data = self
            .contact_repository
            .list_matches(
                actor.workspace_id(),
                &name,
                &request.whatsapp,
                request.email.as_ref(),
            )
            .await?;

        Ok(ListContactMatchesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn finds_the_person_only_in_the_own_workspace_and_requires_a_name() {
        let workspace_id = Uuid::now_v7();
        let saved = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = InMemoryContactRepository::default().with(&saved);
        let use_case = ListContactMatchesUseCase::new(Arc::new(repository));
        let request = |name: &str| ListContactMatchesRequest {
            name: name.into(),
            whatsapp: WhatsApp::parse("62900000009").unwrap(),
            email: None,
        };
        let reader = actor(workspace_id, &["customer:read"]);
        let stranger = actor(Uuid::now_v7(), &["customer:read"]);

        for (who, name, count) in [
            (&reader, " ana inventada ", 1),
            (&reader, "Bia", 0),
            (&stranger, "Ana Inventada", 0),
        ] {
            let found = use_case.handle(who, request(name)).await.unwrap().data;
            assert_eq!(found.len(), count, "{name}");
        }
        let nameless = use_case.handle(&reader, request(" ")).await;
        let error = nameless.err().unwrap().body().error;
        assert_eq!(error.field.as_deref(), Some("name"));
        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, request("Ana")).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
