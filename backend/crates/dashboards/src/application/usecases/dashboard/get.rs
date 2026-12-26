use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::members::{DashboardMembers, owner_of};
use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::Dashboard;

pub struct GetDashboardRequest {
    pub id: Uuid,
}

pub struct GetDashboardUseCase {
    members: Arc<dyn DashboardMembers>,
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl GetDashboardUseCase {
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
        request: GetDashboardRequest,
    ) -> Result<Dashboard, UseCaseError> {
        let owner = owner_of(self.members.as_ref(), actor).await?;
        self.dashboard_repository
            .find(owner, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("dashboard"))
    }
}
