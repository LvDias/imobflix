use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::members::{DashboardMembers, owner_of};
use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::Dashboard;

pub struct ListDashboardsUseCase {
    members: Arc<dyn DashboardMembers>,
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl ListDashboardsUseCase {
    pub fn new(
        members: Arc<dyn DashboardMembers>,
        dashboard_repository: Arc<dyn DashboardRepository>,
    ) -> Self {
        Self {
            members,
            dashboard_repository,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<Vec<Dashboard>, UseCaseError> {
        let owner = owner_of(self.members.as_ref(), actor).await?;
        self.dashboard_repository.list(owner).await
    }
}
