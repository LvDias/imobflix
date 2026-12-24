use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::application::usecases::photo::prepare::PreparePhotoUseCase;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresPhotoRepository;
use crate::infra::images::WebpPreparer;

const PREPARE_INTERVAL: Duration = Duration::from_secs(2);

/// One photo at a time: a photo of 48 megapixels takes about 300 MB of memory.
pub async fn prepare_photos(context: PropertiesContext) {
    let photos = PostgresPhotoRepository::new(context.pool);
    let prepare =
        PreparePhotoUseCase::new(Arc::new(photos), context.storage, Arc::new(WebpPreparer));
    loop {
        match prepare.handle().await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::error!(%error, "photos were not prepared, will run again"),
        }
        sleep(PREPARE_INTERVAL).await;
    }
}
