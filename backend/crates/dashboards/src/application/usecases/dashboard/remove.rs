use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::members::{DashboardMembers, owner_of};
use crate::application::repositories::traits::DashboardRepository;

pub struct RemoveDashboardRequest {
    pub id: Uuid,
}

pub struct RemoveDashboardUseCase {
    members: Arc<dyn DashboardMembers>,
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl RemoveDashboardUseCase {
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
        request: RemoveDashboardRequest,
    ) -> Result<(), UseCaseError> {
        actor.require_change()?;
        let owner = owner_of(self.members.as_ref(), actor).await?;
        if self.dashboard_repository.delete(owner, request.id).await? {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("dashboard"))
        }
    }
}
