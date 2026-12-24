use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    AssignmentOfContactAudit, OwnershipRepository, OwnershipReview,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactData, DataBlock};

#[derive(Default)]
pub struct InMemoryOwnershipRepository {
    contacts: Mutex<Vec<Contact>>,
    kept: Mutex<Option<(DataBlock, ContactData)>>,
    audits: Mutex<Vec<OutboxEvent>>,
    reviews: Vec<OwnershipReview>,
}

impl InMemoryOwnershipRepository {
    pub fn with(self, contact: &Contact) -> Self {
        self.contacts.lock().unwrap().push(contact.clone());
        self
    }

    pub fn keeping(self, block: DataBlock, data: ContactData) -> Self {
        *self.kept.lock().unwrap() = Some((block, data));
        self
    }

    pub fn awaiting(mut self, review: OwnershipReview) -> Self {
        self.reviews.push(review);
        self
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    pub fn stored(&self) -> Vec<Contact> {
        self.contacts.lock().unwrap().clone()
    }
}

#[async_trait]
impl OwnershipRepository for InMemoryOwnershipRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError> {
        Ok(self
            .stored()
            .into_iter()
            .find(|contact| contact.workspace_id() == scope.workspace_id() && contact.id() == id))
    }

    async fn assign(
        &self,
        _scope: Scope,
        contact: &Contact,
        _member_id: Option<Uuid>,
        audit: AssignmentOfContactAudit<'_>,
    ) -> Result<i64, UseCaseError> {
        self.audits.lock().unwrap().push(audit(None)?);
        Ok(contact.version() + 1)
    }

    async fn with_kept_value(
        &self,
        _scope: Scope,
        contact: &Contact,
        block: DataBlock,
    ) -> Result<Option<Contact>, UseCaseError> {
        let kept = self.kept.lock().unwrap().clone();
        kept.filter(|(of, _)| *of == block)
            .map(|(_, data)| contact.updated(data, shared_kernel::clock::now()))
            .transpose()
    }

    async fn restore(
        &self,
        _scope: Scope,
        before: &Contact,
        after: &Contact,
        _block: DataBlock,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut contacts = self.contacts.lock().unwrap();
        contacts.retain(|contact| contact.id() != before.id());
        contacts.push(after.clone());
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    async fn list_reviews(
        &self,
        _scope: Scope,
        _owner_member_id: Option<Uuid>,
        _page: PageRequest,
    ) -> Result<(Vec<OwnershipReview>, u64), UseCaseError> {
        Ok((self.reviews.clone(), self.reviews.len() as u64))
    }

    async fn review(
        &self,
        _scope: Scope,
        id: Uuid,
        _as_repeated: bool,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        if !self.reviews.iter().any(|review| review.contact_id == id) {
            return Err(UseCaseError::NotFound("contact"));
        }
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }
}
