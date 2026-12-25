use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::{
    Corrections, PlanPrice, PriceList, PriceListContent, PriceListDays, PriceListState,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPrice {
    pub floor_plan_id: Uuid,
    pub floor_plan_name: String,
    /// Only in an earlier list that started while it existed.
    pub is_floor_plan_removed: bool,
    pub price: PlanPrice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPriceList {
    pub price_list: PriceList,
    pub state: PriceListState,
    /// Of the development.
    pub catalog_version: i64,
    pub prices: Vec<ListedPrice>,
}

/// What was changed: the price of one floor plan or, without one, the days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceListChange {
    pub floor_plan_name: Option<String>,
    pub from: Option<PlanPrice>,
    pub to: Option<PlanPrice>,
    pub days: Option<(PriceListDays, PriceListDays)>,
    pub changed_by_member_id: Uuid,
    pub changed_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceListNotice {
    pub development_id: Uuid,
    pub development_name: String,
    pub ends_on: Date,
}

/// Refused as a conflict when `catalog_version` is not the one of the development any more.
pub struct PriceListWrite {
    pub workspace_id: Uuid,
    pub development_id: Uuid,
    pub price_list_id: Uuid,
    pub catalog_version: i64,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[async_trait]
pub trait PriceListRepository: Send + Sync {
    /// What this action already saved. Of another person it is not found.
    async fn find_action(
        &self,
        ids: (Uuid, Uuid),
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError>;

    async fn save(
        &self,
        write: PriceListWrite,
        action_id: Uuid,
        content: &PriceListContent,
    ) -> Result<Uuid, UseCaseError>;

    /// Of a development that was not removed. `ids` are of the account and of the development.
    async fn find(
        &self,
        ids: (Uuid, Uuid),
        price_list_id: Uuid,
        today: Date,
    ) -> Result<Option<StoredPriceList>, UseCaseError>;

    /// By the first day, the latest first.
    async fn list(
        &self,
        ids: (Uuid, Uuid),
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<(PriceList, PriceListState)>, u64), UseCaseError>;

    /// The prices of the removed floor plans stay.
    async fn correct(
        &self,
        write: PriceListWrite,
        content: &PriceListContent,
        corrections: &Corrections,
    ) -> Result<(), UseCaseError>;

    /// Erases one that never started, not even before a correction, with its prices and changes.
    async fn remove(&self, write: PriceListWrite) -> Result<(), UseCaseError>;

    async fn list_changes(
        &self,
        ids: (Uuid, Uuid),
        price_list_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PriceListChange>, u64), UseCaseError>;

    /// The ones that started, end until `until` and have no newer one, while some floor plan is
    /// still offered. By the last day.
    async fn list_notices(
        &self,
        workspace_id: Uuid,
        today: Date,
        until: Date,
        page: PageRequest,
    ) -> Result<(Vec<PriceListNotice>, u64), UseCaseError>;
}
