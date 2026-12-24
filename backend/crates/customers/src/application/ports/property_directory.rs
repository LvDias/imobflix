use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::enterprise::value_objects::PropertyUse;

/// What a deal copies from a registered property, and how the deal shows the link.
#[derive(Clone, PartialEq, Eq)]
pub struct RegisteredProperty {
    pub id: Uuid,
    pub version: i64,
    pub code: String,
    pub is_removed: bool,
    /// Its owner was anonymized and it was emptied: a deal keeps its link to it, but none is made.
    pub is_anonymized: bool,
    pub is_for_sale: bool,
    pub title: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    pub sale_price_cents: Option<i64>,
    /// Only to say whether one of them is in the deal.
    pub owner_ids: Vec<Uuid>,
}

#[async_trait]
pub trait PropertyDirectory: Send + Sync {
    /// Removed ones too. None when it is of another account or properties are turned off.
    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<RegisteredProperty>, UseCaseError>;
}
