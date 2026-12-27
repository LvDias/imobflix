use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::PropertyOffer;
use crate::application::scope::Scope;
use crate::enterprise::entities::PropertySearch;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPropertySearch {
    pub search: PropertySearch,
    pub version: i64,
}

pub struct SearchingContact {
    pub contact_id: Uuid,
    pub name: String,
    pub search: PropertySearch,
}

/// With the names of the fields that changed.
pub type PropertySearchAudit<'a> =
    &'a (dyn Fn(&[&'static str]) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

/// A customer that the scope does not see answers 404 when named, and is in no list and no count.
#[async_trait]
pub trait PropertySearchRepository: Send + Sync {
    async fn find(
        &self,
        scope: Scope,
        contact_id: Uuid,
    ) -> Result<Option<StoredPropertySearch>, UseCaseError>;

    /// `version` is the one that was on the screen, and None when there was none. What is already stored is accepted
    /// whatever the version: the answer of the first time was lost.
    async fn save(
        &self,
        scope: Scope,
        author_id: Uuid,
        contact_id: Uuid,
        search: PropertySearch,
        version: Option<i64>,
        audit: PropertySearchAudit<'_>,
    ) -> Result<(), UseCaseError>;

    /// The customers whose search `offer` satisfies in every field that is filled, the search changed last first.
    async fn list_searching(
        &self,
        scope: Scope,
        offer: &PropertyOffer,
        page: PageRequest,
    ) -> Result<(Vec<SearchingContact>, u64), UseCaseError>;
}
