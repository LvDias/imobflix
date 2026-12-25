use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use crate::application::members::{DashboardMembers, owner_of};
use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::{CardData, Dashboard};

pub struct UpdateDashboardRequest {
    pub id: Uuid,
    /// The one that the page read.
    pub version: i32,
    pub name: String,
    pub cards: Vec<CardData>,
}

pub struct UpdateDashboardUseCase {
    members: Arc<dyn DashboardMembers>,
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl UpdateDashboardUseCase {
    pub fn new(
        members: Arc<dyn DashboardMembers>,
        dashboard_repository: Arc<dyn DashboardRepository>,
    ) -> Self {
        Self {
            members,
            dashboard_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDashboardRequest,
    ) -> Result<Dashboard, UseCaseError> {
        actor.require_change()?;
        let owner = owner_of(self.members.as_ref(), actor).await?;
        let mut dashboard = self
            .dashboard_repository
            .find(owner, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("dashboard"))?;
        let conflict = || {
            UseCaseError::Conflict(
                "Este painel mudou em outro lugar. Recarregue e tente de novo.".into(),
            )
        };
        if dashboard.version != request.version {
            return Err(conflict());
        }
        dashboard.change(&request.name, request.cards, clock::now())?;
        if self.dashboard_repository.update(&dashboard).await? {
            Ok(dashboard)
        } else {
            Err(conflict())
        }
    }
}
