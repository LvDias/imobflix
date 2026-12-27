use std::sync::Arc;
use std::time::Duration;

use catalogue::CatalogueContext;
use tokio::time::timeout;

use crate::photo_space::OperatorAlert;

pub const LIMIT: Duration = Duration::from_secs(30);

/// The first round of the routine, which ends what stopped being valid while the API was down. With the catalogue on it
/// comes before the first answer, and when it fails or passes `limit` the catalogue stays off until the next start: the
/// rest of the CRM does not wait more. With the catalogue off nothing opens, so nothing waits.
pub async fn after_the_first_round(
    mut catalogue: CatalogueContext,
    limit: Duration,
    alert: &Arc<OperatorAlert>,
) -> CatalogueContext {
    let context = catalogue.clone();
    // Apart, so that a defect in it does not stop the API.
    let round = tokio::spawn(async move {
        let ended = catalogue::end_requests(&context).await;
        ended
            .inspect_err(|error| tracing::error!(%error, "requests not ended"))
            .is_ok()
    });
    if !catalogue.switches.is_enabled {
        return catalogue;
    }
    if timeout(limit, round)
        .await
        .is_ok_and(|done| done.unwrap_or(false))
    {
        tracing::info!("the first round of the catalogue is done");
        return catalogue;
    }
    tracing::error!("the catalogue stays off until the API starts again");
    catalogue.switches.is_enabled = false;
    let alert = alert.clone();
    tokio::spawn(async move {
        if let Err(error) = alert.catalogue_stays_off().await {
            tracing::error!(%error, "the operation was not told that the catalogue stays off");
        }
    });
    catalogue
}
