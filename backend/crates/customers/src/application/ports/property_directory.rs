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
    pub is_for_sale: bool,
    pub title: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    pub sale_price_cents: Option<i64>,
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
