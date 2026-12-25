use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};

use crate::application::members::{DashboardMembers, owner_of};
use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::{CardData, Dashboard, MAX_DASHBOARDS};

pub struct RegisterDashboardRequest {
    pub name: String,
    pub cards: Vec<CardData>,
}

pub struct RegisterDashboardUseCase {
    members: Arc<dyn DashboardMembers>,
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl RegisterDashboardUseCase {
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
        request: RegisterDashboardRequest,
    ) -> Result<Dashboard, UseCaseError> {
        actor.require_change()?;
        let owner = owner_of(self.members.as_ref(), actor).await?;
        let dashboard = Dashboard::new(owner, &request.name, request.cards, clock::now())?;
        if self
            .dashboard_repository
            .insert(&dashboard, MAX_DASHBOARDS)
            .await?
        {
            Ok(dashboard)
        } else {
            Err(UseCaseError::LimitReached {
                code: "dashboard_limit",
                message: "Você já tem 10 painéis nesta conta. Apague um para criar outro.".into(),
                retry_after: None,
            })
        }
    }
}
