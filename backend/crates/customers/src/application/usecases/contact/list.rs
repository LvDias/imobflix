use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    ContactFilter, ContactRepository, ContactSummary, ContactTerm,
};
use crate::enterprise::value_objects::text::{self, TITLE};
use crate::enterprise::value_objects::{ContactProfile, LeadSource};

pub struct ListContactsRequest {
    pub text: Option<String>,
    pub profile: Option<ContactProfile>,
    pub label_id: Option<Uuid>,
    pub source: Option<LeadSource>,
    pub has_pending_arrival: bool,
    pub has_made_referral: bool,
    pub page: PageRequest,
}

pub struct ListContactsResponse {
    pub data: Vec<ContactSummary>,
    pub meta: PageMeta,
}

pub struct ListContactsUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl ListContactsUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListContactsRequest,
    ) -> Result<ListContactsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let filter = ContactFilter {
            term: text::line("text", request.text, TITLE)?.map(ContactTerm::Text),
            profile: request.profile,
            label_id: request.label_id,
            source: request.source,
            has_pending_arrival: request.has_pending_arrival,
            has_made_referral: request.has_made_referral,
        };
        let (data, total) = self
            .contact_repository
            .list(actor.into(), &filter, request.page)
            .await?;

        Ok(ListContactsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::test_support::{actor, full_contact_data};

    fn request(text: Option<&str>) -> ListContactsRequest {
        ListContactsRequest {
            text: text.map(Into::into),
            profile: None,
            label_id: None,
            source: None,
            has_pending_arrival: false,
            has_made_referral: false,
            page: PageRequest::new(None, Some(1)).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_pages_of_the_own_workspace_and_a_document_as_text_finds_nobody() {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let contact = |workspace_id, name: &str| {
            let data = ContactData {
                name: name.into(),
                ..full_contact_data()
            };
            Contact::new(workspace_id, data, clock::now()).unwrap()
        };
        let repository = InMemoryContactRepository::default()
            .with(&contact(ana, "Caio Inventado"))
            .with(&contact(ana, "Ana Inventada"))
            .with(&contact(bia, "Bia Inventada"));
        let use_case = ListContactsUseCase::new(Arc::new(repository));
        let reader = actor(ana, &["customer:read"]);

        let all = use_case.handle(&reader, request(None)).await.unwrap();
        assert_eq!(all.meta.total, 2);
        assert_eq!(all.data.len(), 1);
        assert_eq!(all.data[0].name, "Ana Inventada");
        let blank = use_case.handle(&reader, request(Some("  "))).await.unwrap();
        assert_eq!(blank.meta.total, 2);
        for (text, total) in [("caio", 1), ("bia", 0), ("52998224725", 0)] {
            let found = use_case.handle(&reader, request(Some(text))).await.unwrap();
            assert_eq!(found.meta.total, total, "{text}");
        }

        let invalid = use_case.handle(&reader, request(Some("a\0"))).await;
        let error = invalid.err().unwrap().body().error;
        assert_eq!(error.field.as_deref(), Some("text"));
        let finance = actor(ana, &["finance:access"]);
        let refused = use_case.handle(&finance, request(None)).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
