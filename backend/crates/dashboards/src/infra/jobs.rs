use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{UseCaseError, clock};
use time::OffsetDateTime;
use tokio::time::sleep;

use crate::application::usecases::dashboard::forget::ForgetDashboardsUseCase;
use crate::context::DashboardsContext;
use crate::infra::database::PostgresDashboardRepository;

const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// One round of the cleanup.
pub async fn erase_of_who_left(
    context: DashboardsContext,
    now: OffsetDateTime,
) -> Result<u64, UseCaseError> {
    let repository = Arc::new(PostgresDashboardRepository::new(context.pool));
    ForgetDashboardsUseCase::new(context.members, repository)
        .handle(now)
        .await
}

pub async fn clean_up(context: DashboardsContext) {
    loop {
        if let Err(error) = erase_of_who_left(context.clone(), clock::now()).await {
            tracing::error!(%error, "the dashboards of who left were not erased, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
