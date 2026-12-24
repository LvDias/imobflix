use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::application::ports::SpaceAlert;
use crate::application::usecases::photo::clean_up::CleanUpPhotosUseCase;
use crate::application::usecases::photo::prepare::PreparePhotoUseCase;
use crate::application::usecases::photo::watch_space::WatchPhotoSpaceUseCase;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresPhotoRepository;
use crate::infra::images::WebpPreparer;

const WATCH_INTERVAL: Duration = Duration::from_secs(60 * 60);
const PREPARE_INTERVAL: Duration = Duration::from_secs(2);

/// One photo at a time: a photo of 48 megapixels takes about 300 MB of memory.
pub async fn prepare_photos(context: PropertiesContext) {
    let photos = PostgresPhotoRepository::new(context.pool, context.photo_space);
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

/// Erases the files that no photo points to and tells the operator when the space is ending.
pub async fn watch_photos(context: PropertiesContext, alert: Arc<dyn SpaceAlert>) {
    let space = context.photo_space;
    let photos = Arc::new(PostgresPhotoRepository::new(context.pool, space.clone()));
    let clean_up = CleanUpPhotosUseCase::new(photos.clone(), context.storage);
    let watch = WatchPhotoSpaceUseCase::new(photos, space, alert);
    loop {
        if let Err(error) = clean_up.handle().await {
            tracing::error!(%error, "photo files were not cleaned, will run again");
        }
        if let Err(error) = watch.handle().await {
            tracing::error!(%error, "the space of photos was not checked, will run again");
        }
        sleep(WATCH_INTERVAL).await;
    }
}
