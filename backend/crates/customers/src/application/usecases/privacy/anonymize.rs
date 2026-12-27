use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::authorize;
use crate::application::audit::contact_anonymized;
use crate::application::repositories::traits::{
    AnonymizeResult, Erased, PrivacyRepository, ShownToErase,
};
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::value_objects::retention;

pub struct AnonymizeContactRequest {
    pub id: Uuid,
    pub name: String,
    pub shown: ShownToErase,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AnonymizeAttempt {
    Anonymized,
    Retained {
        closed_on: Date,
        allowed_on: Date,
        as_owner: bool,
        of_rental: bool,
    },
}

pub struct AnonymizeContactResponse {
    pub data: AnonymizeAttempt,
}

pub struct AnonymizeContactUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
    storage: Arc<dyn Storage>,
}

impl AnonymizeContactUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>, storage: Arc<dyn Storage>) -> Self {
        Self {
            privacy_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AnonymizeContactRequest,
    ) -> Result<AnonymizeContactResponse, UseCaseError> {
        authorize(actor)?;

        let workspace_id = actor.workspace_id();
        let audit = |erased: &Erased| contact_anonymized(actor, request.id, erased);
        let result = self
            .privacy_repository
            .anonymize(
                actor.into(),
                request.id,
                &request.name,
                &request.shown,
                clock::now(),
                &audit,
            )
            .await?;
        let data = match result {
            AnonymizeResult::OtherName => {
                return Err(UseCaseError::validation("name", "O nome não confere."));
            }
            AnonymizeResult::Retained {
                closed_on,
                as_owner,
                of_rental,
            } => AnonymizeAttempt::Retained {
                closed_on,
                as_owner,
                of_rental,
                allowed_on: retention::may_erase_from(closed_on),
            },
            AnonymizeResult::Anonymized(erased) => {
                for key in &erased.storage_keys {
                    delete_file(self.storage.as_ref(), workspace_id, key).await;
                }
                AnonymizeAttempt::Anonymized
            }
        };

        Ok(AnonymizeContactResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{Channel, InMemoryStorage};
    use time::macros::date;

    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    const KEY: &str = "contact-documents/a.pdf";

    fn request(contact: &Contact, name: &str) -> AnonymizeContactRequest {
        AnonymizeContactRequest {
            id: contact.id(),
            name: name.into(),
            shown: ShownToErase::default(),
        }
    }

    async fn storage(workspace_id: Uuid) -> Arc<InMemoryStorage> {
        let storage = Arc::new(InMemoryStorage::default());
        let put = storage.put(workspace_id, KEY, vec![1], "application/pdf");
        put.await.unwrap();
        storage
    }

    #[tokio::test]
    async fn the_files_leave_the_bucket_and_the_audit_has_only_ids() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let document = Uuid::now_v7();
        let mut repository = InMemoryPrivacyRepository::default();
        repository.erased = Erased {
            property_ids: Vec::new(),
            authorization_ids: Vec::new(),
            rental_file_ids: Vec::new(),
            erasure_request_ids: Vec::new(),
            deal_ids: Vec::new(),
            contact_document_ids: vec![document],
            storage_keys: vec![KEY.into()],
            unit_ids: Vec::new(),
            reservation_ids: Vec::new(),
        };
        let repository = Arc::new(repository.with(&contact));
        let storage = storage(workspace_id).await;
        let use_case = AnonymizeContactUseCase::new(repository.clone(), storage.clone());
        let manager = actor(workspace_id, &["customer:manage"]);
        let machine = Actor::new(
            Uuid::now_v7(),
            workspace_id,
            vec!["customer:manage".into()],
            Channel::Mcp,
        );

        for (who, name, status) in [
            (
                &actor(workspace_id, &["customer:write"]),
                "Ana Inventada",
                403,
            ),
            (&machine, "Ana Inventada", 403),
            (
                &actor(Uuid::now_v7(), &["customer:manage"]),
                "Ana Inventada",
                404,
            ),
            (&manager, "Bia", 422),
        ] {
            let refused = use_case.handle(who, request(&contact, name)).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        assert!(storage.get(workspace_id, KEY).is_some());

        let done = use_case.handle(&manager, request(&contact, "ana inventada"));
        assert_eq!(done.await.unwrap().data, AnonymizeAttempt::Anonymized);
        assert!(storage.get(workspace_id, KEY).is_none());
        let [event] = repository.events().try_into().unwrap();
        assert_eq!(event.payload["action"], "deleted");
        assert_eq!(
            event.payload["changes"],
            json!({ "anonymized": true, "deal_ids": [], "contact_document_ids": [document] })
        );
    }

    #[tokio::test]
    async fn a_recent_closing_says_from_when_it_is_allowed_and_keeps_the_files() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let closed_on = date!(2026 - 12 - 22);
        let mut repository = InMemoryPrivacyRepository::default();
        repository.refuses_erasure = Some(AnonymizeResult::Retained {
            closed_on,
            as_owner: true,
            of_rental: false,
        });
        let storage = storage(workspace_id).await;
        let use_case =
            AnonymizeContactUseCase::new(Arc::new(repository.with(&contact)), storage.clone());

        let refused = use_case
            .handle(
                &actor(workspace_id, &["customer:manage"]),
                request(&contact, "Ana Inventada"),
            )
            .await;

        assert_eq!(
            refused.unwrap().data,
            AnonymizeAttempt::Retained {
                closed_on,
                as_owner: true,
                of_rental: false,
                allowed_on: date!(2031 - 12 - 22),
            }
        );
        assert!(storage.get(workspace_id, KEY).is_some());
    }
}
