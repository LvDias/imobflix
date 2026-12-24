use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{ContactRecord, ContactRepository};
use crate::application::usecases::departure::HoldShown;

pub struct GetContactRequest {
    pub id: Uuid,
}

pub struct GetContactResponse {
    pub data: ContactRecord,
    pub hold: Option<HoldShown>,
}

pub struct GetContactUseCase {
    contact_repository: Arc<dyn ContactRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl GetContactUseCase {
    pub fn new(
        contact_repository: Arc<dyn ContactRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            contact_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetContactRequest,
    ) -> Result<GetContactResponse, UseCaseError> {
        actor.require("customer:read")?;

        let id = request.id;
        let data = match self.contact_repository.find(actor.into(), id).await? {
            Some(record) => Some(record),
            None => {
                self.contact_repository
                    .find_anonymized(actor.into(), id)
                    .await?
            }
        }
        .ok_or(UseCaseError::NotFound("contact"))?;

        let held = data.origin.as_ref().and_then(|origin| origin.hold);
        let hold = match held {
            Some((until, member_id)) => {
                let members = self.members.list(actor.workspace_id()).await?;
                Some(HoldShown::new(until, member_id, &members))
            }
            None => None,
        };

        Ok(GetContactResponse { data, hold })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_reads_customers_of_the_workspace_finds_it() {
        let workspace_id = Uuid::now_v7();
        let saved = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = InMemoryContactRepository::default().with(&saved);
        let use_case = GetContactUseCase::new(
            Arc::new(repository),
            Arc::new(InMemoryMemberDirectory::default()),
        );
        let id = saved.id();

        let reader = actor(workspace_id, &["customer:read"]);
        let found = use_case.handle(&reader, GetContactRequest { id }).await;
        assert!(found.unwrap().data.contact == saved);

        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        let missing = use_case.handle(&stranger, GetContactRequest { id }).await;
        assert!(matches!(missing, Err(UseCaseError::NotFound("contact"))));

        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, GetContactRequest { id }).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }

    #[tokio::test]
    async fn an_anonymized_contact_still_opens_with_the_day_it_was_erased() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let id = contact.id();
        let today = clock::business_date(clock::now());
        let mut repository = InMemoryContactRepository::default();
        repository.anonymized = Some(ContactRecord {
            origin: None,
            contact,
            labels: Vec::new(),
            anonymized_on: Some(today),
        });
        let use_case = GetContactUseCase::new(
            Arc::new(repository),
            Arc::new(InMemoryMemberDirectory::default()),
        );

        let reader = actor(workspace_id, &["customer:read"]);
        let found = use_case.handle(&reader, GetContactRequest { id }).await;
        assert_eq!(found.unwrap().data.anonymized_on, Some(today));
        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        let missing = use_case.handle(&stranger, GetContactRequest { id }).await;
        assert!(matches!(missing, Err(UseCaseError::NotFound("contact"))));
    }
}
