use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use super::PropertyChange;
use crate::application::scope::SeenBy;
use crate::enterprise::entities::{PropertyRecord, SideRequest, TeamMember};
use crate::enterprise::value_objects::SideRequestStatus;

pub const NO_LONGER_OPEN: &str = "Este pedido não vale mais.";
/// Never why: the reason may be that somebody asked to erase the data of the owner (criterion 46).
pub const NOT_THIS_SIDE_NOW: &str =
    "Este imóvel não pode mudar de lado agora. Fale com o titular ou um administrador.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedSideRequest {
    pub request: SideRequest,
    pub code: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SideRequestFilter {
    pub property_id: Option<Uuid>,
    pub status: Option<SideRequestStatus>,
    /// Only the open ones that this person answers.
    pub answerable_by: Option<TeamMember>,
}

/// Every write holds the property, and refuses when whose it is changed since `property` was read.
#[async_trait]
pub trait SideRequestRepository: Send + Sync {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ListedSideRequest>, UseCaseError>;

    /// The open ones first, and then the last ones asked.
    async fn list(
        &self,
        seen: SeenBy,
        filter: SideRequestFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListedSideRequest>, u64), UseCaseError>;

    async fn open(
        &self,
        actor: &Actor,
        property: &PropertyRecord,
        request: &SideRequest,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// The property changes side together with it.
    async fn accept(
        &self,
        actor: &Actor,
        request: &SideRequest,
        change: PropertyChange,
    ) -> Result<(), UseCaseError>;

    /// Refused or cancelled, as `status` says.
    async fn close(
        &self,
        actor: &Actor,
        property: &PropertyRecord,
        request: &SideRequest,
        status: SideRequestStatus,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
