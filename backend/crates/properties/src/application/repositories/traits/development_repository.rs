use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::StatePlaces;
use crate::enterprise::entities::{
    Developer, Development, FloorPlan, Photo, PriceList, PricedPlan,
};
use crate::enterprise::value_objects::{DevelopmentEventKind, DevelopmentSection, Works};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDevelopment {
    pub development: Development,
    pub developer: Developer,
    /// The last one that started, in force or expired.
    pub price_list: Option<PriceList>,
    pub next_price_list: Option<PriceList>,
    pub price_lists_count: i64,
    /// Without the ones of the floor plans.
    pub photos_count: i64,
    /// By bedrooms and then by area, without the removed ones.
    pub floor_plans: Vec<PricedPlan>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SameName {
    pub id: Uuid,
    pub name: String,
    pub developer_name: String,
    pub district: String,
}

pub struct DevelopmentChange {
    pub kind: DevelopmentEventKind,
    pub before: Development,
    pub after: Development,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

pub struct FloorPlanChange {
    pub kind: DevelopmentEventKind,
    pub before: FloorPlan,
    pub after: FloorPlan,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevelopmentSort {
    Updated,
    PriceAsc,
    DeliveryAsc,
}

#[derive(Debug, Clone)]
pub struct DevelopmentFilter {
    pub text: Option<String>,
    pub state: Option<String>,
    pub city: Option<String>,
    pub district: Option<String>,
    pub works: Option<Works>,
    pub bedrooms_from: Option<i16>,
    pub price_from: Option<i64>,
    pub price_to: Option<i64>,
    pub sort: DevelopmentSort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedDevelopment {
    pub id: Uuid,
    pub name: String,
    pub developer_name: String,
    pub city: String,
    pub district: String,
    pub removed_at: OffsetDateTime,
    pub removed_by_member_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevelopmentEvent {
    pub kind: DevelopmentEventKind,
    pub sections: Vec<DevelopmentSection>,
    pub floor_plan_name: Option<String>,
    pub price_list_starts_on: Option<Date>,
    pub changed_by_member_id: Uuid,
    pub changed_at: OffsetDateTime,
}

/// `today` is read once by who calls, so an answer never mixes two days.
#[async_trait]
pub trait DevelopmentRepository: Send + Sync {
    /// What this action already registered. Of another person it is not found.
    async fn find_action(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError>;

    /// In the same city, never a removed one.
    async fn find_same_name(
        &self,
        development: &Development,
    ) -> Result<Option<SameName>, UseCaseError>;

    /// As it is written in the account, whatever the case and the accents of `name`.
    async fn find_developer_name(
        &self,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<Option<String>, UseCaseError>;

    async fn register(
        &self,
        development: &Development,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        today: Date,
    ) -> Result<Option<StoredDevelopment>, UseCaseError>;

    async fn find_removed(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Development>, UseCaseError>;

    /// Another developer is chosen by its name, and the previous one leaves when nothing uses it.
    async fn save(&self, change: DevelopmentChange) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        filter: &DevelopmentFilter,
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<StoredDevelopment>, u64), UseCaseError>;

    async fn list_removed(
        &self,
        workspace_id: Uuid,
        only_registered_by: Option<Uuid>,
        page: PageRequest,
    ) -> Result<(Vec<RemovedDevelopment>, u64), UseCaseError>;

    async fn list_places(&self, workspace_id: Uuid) -> Result<Vec<StatePlaces>, UseCaseError>;

    async fn list_history(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<DevelopmentEvent>, u64), UseCaseError>;

    /// Only the ones of some development that was not removed.
    async fn list_developers(
        &self,
        workspace_id: Uuid,
        text: Option<&str>,
        page: PageRequest,
    ) -> Result<(Vec<Developer>, u64), UseCaseError>;

    async fn find_developer(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Developer>, UseCaseError>;

    async fn rename_developer(
        &self,
        renamed: &Developer,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}

#[async_trait]
pub trait FloorPlanRepository: Send + Sync {
    async fn find_action(
        &self,
        development: &Development,
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError>;

    async fn add(
        &self,
        floor_plan: &FloorPlan,
        member_id: Uuid,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    /// A removed one keeps its prices: they show what was offered while it existed.
    /// Gives the photos of the one that it removes, whose files nothing points to any more.
    async fn save(&self, change: FloorPlanChange) -> Result<Vec<Photo>, UseCaseError>;
}
