use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};

use crate::application::members::DashboardMembers;
use crate::application::repositories::traits::DashboardRepository;

/// An account that is closed ends every membership, and a withdrawal gives them back within 30 days: the dashboards
/// have to be there.
const KEPT_AFTER_THE_END: Duration = Duration::days(60);

/// Erases the dashboards of a membership that ended, which nobody can open.
pub struct ForgetDashboardsUseCase {
    members: Arc<dyn DashboardMembers>,
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl ForgetDashboardsUseCase {
    pub fn new(
        members: Arc<dyn DashboardMembers>,
        dashboard_repository: Arc<dyn DashboardRepository>,
    ) -> Self {
        Self {
            members,
            dashboard_repository,
        }
    }

    pub async fn handle(&self, now: OffsetDateTime) -> Result<u64, UseCaseError> {
        let with_dashboards = self.dashboard_repository.members().await?;
        let ended = self
            .members
            .ended_before(&with_dashboards, now - KEPT_AFTER_THE_END)
            .await?;
        self.dashboard_repository.delete_of(&ended).await
    }
}
