use std::sync::Arc;
use std::time::Duration;

use shared_kernel::clock;
use sqlx::PgPool;
use tokio::time::sleep;

use crate::application::ports::SpendMailer;
use crate::application::usecases::spend::forget_logins::ForgetLoginsUseCase;
use crate::application::usecases::spend::warn::WarnOfSpendUseCase;
use crate::enterprise::entities::Ceilings;
use crate::infra::database::PostgresSpendRepository;

const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const WARNING_INTERVAL: Duration = Duration::from_secs(5 * 60);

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

/// Without a mailer the warning goes only to the log.
pub async fn warn_of_spend(pool: PgPool, ceilings: Ceilings, mailer: Option<Arc<dyn SpendMailer>>) {
    let spend_repository = Arc::new(PostgresSpendRepository::new(pool));
    let warning = WarnOfSpendUseCase::new(ceilings.everyone, spend_repository, mailer);
    loop {
        if let Err(error) = warning.handle(clock::now()).await {
            tracing::error!(%error, "the spend of the chat was not checked or warned of, will run again");
        }
        sleep(WARNING_INTERVAL).await;
    }
}
