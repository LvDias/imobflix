use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::Date;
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

/// What a deal copies from a development, and how the deal shows the link.
#[derive(Clone, PartialEq, Eq)]
pub struct RegisteredDevelopment {
    pub id: Uuid,
    pub version: i64,
    /// Of its floor plans and price lists.
    pub catalog_version: i64,
    pub is_removed: bool,
    pub name: String,
    pub developer_name: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    /// The one that was asked for, when it is of this development.
    pub floor_plan: Option<RegisteredFloorPlan>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RegisteredFloorPlan {
    pub id: Uuid,
    pub version: i64,
    pub is_removed: bool,
    pub name: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    pub price: Option<ListedPrice>,
}

/// In the last price list that started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedPrice {
    pub price_cents: i64,
    pub is_in_force: bool,
    /// The last day, which still counts.
    pub ends_on: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloorPlanLink {
    pub id: Uuid,
    pub is_removed: bool,
}

#[async_trait]
pub trait PropertyDirectory: Send + Sync {
    /// Removed ones too. None when it is of another account or properties are turned off.
    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<RegisteredProperty>, UseCaseError>;

    /// False while developments are turned off.
    fn has_developments(&self) -> bool;

    /// A removed one too. None when it is of another account or developments are turned off.
    async fn find_development(
        &self,
        actor: &Actor,
        id: Uuid,
        floor_plan_id: Option<Uuid>,
    ) -> Result<Option<RegisteredDevelopment>, UseCaseError>;

    /// Removed ones too, but not the ones of a removed development.
    async fn list_floor_plans(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<FloorPlanLink>, UseCaseError>;
}
