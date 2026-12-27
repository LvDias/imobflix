use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{Unit, UnitAction};
use crate::enterprise::value_objects::UnitEventKind;

pub struct UnitChange {
    /// Of the development and of the unit.
    pub ids: (Uuid, Uuid),
    pub version: i64,
    pub action: UnitAction,
    pub actor: Actor,
    pub member_id: Uuid,
    pub at: OffsetDateTime,
    pub audit: OutboxEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitFilter {
    pub floor_plan_id: Option<Uuid>,
    pub is_removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitEvent {
    pub kind: UnitEventKind,
    pub from_ends_at: Option<OffsetDateTime>,
    pub to_ends_at: Option<OffsetDateTime>,
    pub changed_by_member_id: Uuid,
    pub changed_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReservedUnit {
    pub development_name: String,
    pub unit: Unit,
}

/// Always of a development that was not removed. The deal of a reservation is told only to who sees it.
#[async_trait]
pub trait UnitRepository: Send + Sync {
    /// A repetition by the same person answers the first one, and of another person it is not found.
    async fn add(
        &self,
        unit: &Unit,
        member_id: Uuid,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    /// A removed one too.
    async fn find(&self, actor: &Actor, ids: (Uuid, Uuid)) -> Result<Option<Unit>, UseCaseError>;

    async fn list(
        &self,
        actor: &Actor,
        development_id: Uuid,
        filter: UnitFilter,
        page: PageRequest,
    ) -> Result<(Vec<Unit>, u64), UseCaseError>;

    /// The rules of `Unit::after` are asked again with the deal, the development and the unit locked. The same
    /// reservation sent again writes nothing.
    async fn save(&self, change: UnitChange) -> Result<(), UseCaseError>;

    async fn list_history(
        &self,
        workspace_id: Uuid,
        ids: (Uuid, Uuid),
        page: PageRequest,
    ) -> Result<(Vec<UnitEvent>, u64), UseCaseError>;

    /// Every one with a reservation that nobody answered, by its end.
    async fn list_reserved(&self, actor: &Actor) -> Result<Vec<ReservedUnit>, UseCaseError>;
}
