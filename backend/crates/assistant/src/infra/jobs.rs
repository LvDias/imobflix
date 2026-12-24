use std::sync::Arc;
use std::time::Duration;

use shared_kernel::clock;
use sqlx::PgPool;
use tokio::time::sleep;

use crate::application::usecases::spend::forget_logins::ForgetLoginsUseCase;
use crate::infra::database::PostgresSpendRepository;

const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Runs also while the server has no chat: what it already spent is still there.
pub async fn clean_up(pool: PgPool) {
    let logins = ForgetLoginsUseCase::new(Arc::new(PostgresSpendRepository::new(pool)));
    loop {
        if let Err(error) = logins.handle(clock::now()).await {
            tracing::error!(%error, "old logins were not taken out of the spend, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
