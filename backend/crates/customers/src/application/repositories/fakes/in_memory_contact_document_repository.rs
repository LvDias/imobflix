use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    ContactDocumentRepository, DocumentOwner, MAX_DOCUMENTS,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::ContactDocument;

#[derive(Default)]
pub struct InMemoryContactDocumentRepository {
    pub contacts: Vec<(Uuid, Uuid)>,
    pub departed: Vec<Uuid>,
    pub fails_to_write: bool,
    pub fails_on_workspace: Option<Uuid>,
    pub documents: Mutex<Vec<ContactDocument>>,
    pub audits: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryContactDocumentRepository {
    pub fn with(self, document: ContactDocument) -> Self {
        self.documents.lock().unwrap().push(document);
        self
    }

    pub fn stored(&self) -> Vec<ContactDocument> {
        self.documents.lock().unwrap().clone()
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    fn audit(&self, event: OutboxEvent) -> Result<(), UseCaseError> {
        if self.fails_to_write {
            return Err(UseCaseError::Internal("write failed".into()));
        }
        self.audits.lock().unwrap().push(event);
        Ok(())
    }
}

fn belongs_to(document: &ContactDocument, owner: DocumentOwner) -> bool {
    match owner {
        DocumentOwner::Contact(id) => document.data().contact_id == Some(id),
        DocumentOwner::Deal(id) => document.data().deal_id == Some(id),
    }
}

#[async_trait]
impl ContactDocumentRepository for InMemoryContactDocumentRepository {
    async fn check_room(
        &self,
        _scope: Scope,
        document: &ContactDocument,
    ) -> Result<(), UseCaseError> {
        let Some(contact_id) = document.data().contact_id else {
            return Ok(());
        };
        let workspace_id = document.workspace_id();
        if !self.contacts.contains(&(workspace_id, contact_id)) {
            return Err(UseCaseError::NotFound("contact"));
        }
        let owner = DocumentOwner::Contact(contact_id);
        if self
            .list(Scope::everything_in(workspace_id), owner)
            .await?
            .len() as i64
            >= MAX_DOCUMENTS
        {
            return Err(UseCaseError::validation("file", "cheio"));
        }
        Ok(())
    }

    async fn register(
        &self,
        _scope: Scope,
        document: &ContactDocument,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.check_room(Scope::everything_in(document.workspace_id()), document)
            .await?;
        self.audit(audit)?;
        self.documents.lock().unwrap().push(document.clone());
        Ok(())
    }

    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ContactDocument>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .stored()
            .into_iter()
            .find(|document| document.workspace_id() == workspace_id && document.id() == id))
    }

    async fn list(
        &self,
        scope: Scope,
        owner: DocumentOwner,
    ) -> Result<Vec<ContactDocument>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut documents = self.stored();
        documents.retain(|document| {
            document.workspace_id() == workspace_id && belongs_to(document, owner)
        });
        Ok(documents)
    }

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        self.find(Scope::everything_in(workspace_id), id)
            .await?
            .ok_or(UseCaseError::NotFound("contact document"))?;
        self.audit(audit)?;
        self.documents
            .lock()
            .unwrap()
            .retain(|document| document.id() != id);
        Ok(())
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        self.audit(audit)
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self.contacts.iter().map(|(id, _)| *id).collect())
    }

    async fn departed_user_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self.departed.clone())
    }

    async fn keys_in_use(
        &self,
        workspace_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError> {
        if self.fails_on_workspace == Some(workspace_id) {
            return Err(UseCaseError::Internal("read failed".into()));
        }
        Ok(self
            .stored()
            .iter()
            .filter(|document| document.workspace_id() == workspace_id)
            .map(|document| document.storage_key().to_string())
            .filter(|key| keys.contains(key))
            .collect())
    }
}
