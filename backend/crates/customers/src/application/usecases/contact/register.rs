use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};

use super::ContactChanges;
use crate::application::audit::contact_event;
use crate::application::repositories::traits::{ContactRecord, ContactRepository};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactData};
use crate::enterprise::value_objects::{Ownership, WhatsApp};

pub struct RegisterContactRequest {
    pub name: String,
    pub whatsapp: WhatsApp,
    pub details: ContactChanges,
    pub ownership: Option<Ownership>,
}

pub struct RegisterContactResponse {
    pub data: ContactRecord,
}

pub struct RegisterContactUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl RegisterContactUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterContactRequest,
    ) -> Result<RegisterContactResponse, UseCaseError> {
        request.details.authorize(actor)?;

        let origin = Scope::from(actor).origin(request.ownership)?;
        let now = clock::now();
        let data = ContactData::named(request.name, request.whatsapp, now);
        let contact = Contact::new(actor.workspace_id(), request.details.apply(data)?, now)?;
        let audit = contact_event(actor, AuditAction::Created, None, &contact)?;
        self.contact_repository
            .register(actor.into(), &contact, origin, audit)
            .await?;

        Ok(RegisterContactResponse {
            data: ContactRecord {
                contact,
                labels: Vec::new(),
                anonymized_on: None,
                origin: origin.map(Into::into),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{Document, DocumentType};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::value_objects::{LeadSource, Rg};
    use crate::test_support::actor;

    fn request(details: ContactChanges) -> RegisterContactRequest {
        RegisterContactRequest {
            ownership: None,
            name: "Ana Inventada".into(),
            whatsapp: WhatsApp::parse("62900000001").unwrap(),
            details,
        }
    }

    fn with_document() -> ContactChanges {
        ContactChanges {
            document: Some(Some(
                Document::parse(DocumentType::Cpf, "52998224725").unwrap(),
            )),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn a_name_and_a_whatsapp_are_stored_and_audited() {
        let repository = Arc::new(InMemoryContactRepository::default());
        let use_case = RegisterContactUseCase::new(repository.clone());
        let writer = actor(Uuid::now_v7(), &["customer:write"]);

        let record = use_case
            .handle(&writer, request(ContactChanges::default()))
            .await
            .unwrap()
            .data;

        assert_eq!(record.contact.workspace_id(), writer.workspace_id());
        assert!(repository.stored() == [record.contact]);
        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].payload["action"], "created");
    }

    #[tokio::test]
    async fn without_customer_document_a_used_and_a_free_document_are_refused_alike() {
        let repository = Arc::new(InMemoryContactRepository::default());
        let use_case = RegisterContactUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let broker = actor(workspace_id, &["customer:write", "customer:document"]);
        let assistant = actor(workspace_id, &["customer:write"]);
        let rg = ContactChanges {
            rg: Some(Some(Rg::parse("1234567").unwrap())),
            ..Default::default()
        };
        let issuer = ContactChanges {
            rg_issuer: Some(Some("SSP/GO".into())),
            ..Default::default()
        };

        for details in [with_document(), rg, issuer] {
            let free = use_case.handle(&assistant, request(details)).await;
            assert!(matches!(free, Err(UseCaseError::Forbidden)));
        }
        use_case
            .handle(&broker, request(with_document()))
            .await
            .unwrap();
        let used = use_case.handle(&assistant, request(with_document())).await;
        assert!(matches!(used, Err(UseCaseError::Forbidden)));
        let repeated = use_case.handle(&broker, request(with_document())).await;
        let error = repeated.err().unwrap().body().error;
        assert_eq!(error.field.as_deref(), Some("document"));
        assert_eq!(repository.stored().len(), 1);
    }

    #[tokio::test]
    async fn the_source_site_and_a_reader_are_refused() {
        let repository = Arc::new(InMemoryContactRepository::default());
        let use_case = RegisterContactUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let site = ContactChanges {
            source: Some(Some(LeadSource::Site)),
            ..Default::default()
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let error = use_case.handle(&writer, request(site)).await.err().unwrap();
        assert_eq!(error.body().error.field.as_deref(), Some("source"));

        let reader = actor(workspace_id, &["customer:read"]);
        let refused = use_case
            .handle(&reader, request(ContactChanges::default()))
            .await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        assert!(repository.stored().is_empty());
    }
}
