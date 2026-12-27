use std::time::Duration;

use shared_kernel::{UseCaseError, clock};
use sqlx::PgPool;
use tokio::time::sleep;

use super::database::PostgresCountingRepository;
use super::events::end_requests;
use crate::application::repositories::traits::CountingRepository;
use crate::context::CatalogueContext;

const ENDING_INTERVAL: Duration = Duration::from_secs(5 * 60);
const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// It waits first: who starts the API already awaited one round, before it answers.
pub async fn keep_ending_requests(context: CatalogueContext) {
    loop {
        sleep(ENDING_INTERVAL).await;
        if let Err(error) = end_requests(&context).await {
            tracing::error!(%error, "the requests of the catalogue were not ended, will run again");
        }
    }
}

/// One round of the cleanup of criterion 32.
pub async fn erase_old_readings(pool: &PgPool) -> Result<(), UseCaseError> {
    let counting = PostgresCountingRepository::new(pool.clone());
    counting.erase_old(clock::business_date(clock::now())).await
}

/// Also with the catalogue off: what was read still has its days.
pub async fn clean_up(pool: PgPool) {
    loop {
        if let Err(error) = erase_old_readings(&pool).await {
            tracing::error!(%error, "the old readings of the catalogue were not erased, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
