use std::sync::Arc;

use shared_kernel::{Actor, Document, DocumentType, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::{
    ContactFilter, ContactRepository, ContactSummary, ContactTerm,
};
use crate::enterprise::value_objects::WhatsApp;

pub enum IdentityTerm {
    Document(String),
    DocumentOrWhatsApp(String),
}

pub struct SearchContactsRequest {
    pub term: IdentityTerm,
    pub page: PageRequest,
}

pub struct SearchContactsResponse {
    pub data: Vec<ContactSummary>,
    pub meta: PageMeta,
}

pub struct SearchContactsUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl SearchContactsUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SearchContactsRequest,
    ) -> Result<SearchContactsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let term = match request.term {
            IdentityTerm::Document(value) => {
                actor.require("customer:document")?;
                ContactTerm::Identity {
                    document: Some(any_document(&value)?),
                    whatsapp: None,
                }
            }
            IdentityTerm::DocumentOrWhatsApp(value) => {
                let whatsapp = WhatsApp::parse(&value).map_err(|_| {
                    UseCaseError::validation(
                        "document_or_whatsapp",
                        "Informe um WhatsApp ou CPF válido.",
                    )
                })?;
                let document = actor
                    .require("customer:document")
                    .and_then(|()| Document::parse(DocumentType::Cpf, &value))
                    .ok();
                ContactTerm::Identity {
                    document,
                    whatsapp: Some(whatsapp),
                }
            }
        };
        let filter = ContactFilter {
            term: Some(term),
            ..Default::default()
        };
        let (data, total) = self
            .contact_repository
            .list(actor.workspace_id(), &filter, request.page)
            .await?;

        Ok(SearchContactsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

fn any_document(value: &str) -> Result<Document, UseCaseError> {
    Document::parse(DocumentType::Cpf, value)
        .or_else(|_| Document::parse(DocumentType::Cnpj, value))
        .map_err(|_| UseCaseError::validation("document", "Informe um CPF ou CNPJ válido."))
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::test_support::actor;

    const AMBIGUOUS: &str = "62999989970";

    struct Scenario {
        use_case: SearchContactsUseCase,
        workspace_id: Uuid,
    }

    fn scenario(with_document: bool) -> Scenario {
        let workspace_id = Uuid::now_v7();
        let contact = |workspace_id, name: &str, whatsapp: &str, document: Option<&str>| {
            let whatsapp = WhatsApp::parse(whatsapp).unwrap();
            let data = ContactData {
                document: document.map(|value| any_document(value).unwrap()),
                ..ContactData::named(name.into(), whatsapp, clock::now())
            };
            Contact::new(workspace_id, data, clock::now()).unwrap()
        };
        let document = with_document.then_some(AMBIGUOUS);
        let repository = InMemoryContactRepository::default()
            .with(&contact(
                workspace_id,
                "Do Documento",
                "62900000001",
                document,
            ))
            .with(&contact(workspace_id, "Do WhatsApp", AMBIGUOUS, None))
            .with(&contact(
                workspace_id,
                "Empresa",
                "62900000002",
                Some("12ABC34501DE35"),
            ))
            .with(&contact(
                Uuid::now_v7(),
                "De Fora",
                AMBIGUOUS,
                Some(AMBIGUOUS),
            ));
        Scenario {
            use_case: SearchContactsUseCase::new(Arc::new(repository)),
            workspace_id,
        }
    }

    impl Scenario {
        async fn search(
            &self,
            permissions: &[&str],
            term: IdentityTerm,
        ) -> Result<Vec<String>, UseCaseError> {
            let page = PageRequest::default();
            self.use_case
                .handle(
                    &actor(self.workspace_id, permissions),
                    SearchContactsRequest { term, page },
                )
                .await
                .map(|found| {
                    assert_eq!(found.meta.total, found.data.len() as u64);
                    found.data.into_iter().map(|contact| contact.name).collect()
                })
        }
    }

    fn ambiguous(value: &str) -> IdentityTerm {
        IdentityTerm::DocumentOrWhatsApp(value.into())
    }

    fn document(value: &str) -> IdentityTerm {
        IdentityTerm::Document(value.into())
    }

    const BROKER: &[&str] = &["customer:read", "customer:document"];
    const ASSISTANT: &[&str] = &["customer:read"];

    #[tokio::test]
    async fn with_the_permission_an_ambiguous_number_finds_by_document_or_whatsapp() {
        let found = scenario(true).search(BROKER, ambiguous(AMBIGUOUS)).await;
        assert_eq!(found.unwrap(), ["Do Documento", "Do WhatsApp"]);
    }

    #[tokio::test]
    async fn without_the_permission_the_answer_is_the_same_whether_the_document_exists() {
        for with_document in [true, false] {
            let scenario = scenario(with_document);
            let found = scenario.search(ASSISTANT, ambiguous(AMBIGUOUS)).await;
            assert_eq!(found.unwrap(), ["Do WhatsApp"]);
        }
    }

    #[tokio::test]
    async fn an_invalid_ambiguous_term_gives_everyone_the_same_error() {
        let scenario = scenario(true);
        for value in ["", "11144477735", "123"] {
            let [broker, assistant] = [
                scenario.search(BROKER, ambiguous(value)).await,
                scenario.search(ASSISTANT, ambiguous(value)).await,
            ]
            .map(|result| result.unwrap_err().body().error);
            assert_eq!(broker.field.as_deref(), Some("document_or_whatsapp"));
            assert_eq!(broker.field, assistant.field);
            assert_eq!(broker.message, assistant.message);
        }
    }

    #[tokio::test]
    async fn a_whole_document_needs_the_permission_before_anything_else() {
        let scenario = scenario(true);
        for value in ["12.ABC.345/01DE-35", "invalid"] {
            let refused = scenario.search(ASSISTANT, document(value)).await;
            assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        }
        let found = scenario
            .search(BROKER, document("12.abc.345/01de-35"))
            .await;
        assert_eq!(found.unwrap(), ["Empresa"]);
        let found = scenario.search(BROKER, document("629.999.899-70")).await;
        assert_eq!(found.unwrap(), ["Do Documento"]);
        let invalid = scenario.search(BROKER, document("invalid")).await;
        let error = invalid.unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("document"));
        let finance = scenario.search(&[], ambiguous(AMBIGUOUS)).await;
        assert!(matches!(finance, Err(UseCaseError::Forbidden)));
    }
}
