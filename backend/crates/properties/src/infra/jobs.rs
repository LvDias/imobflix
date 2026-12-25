use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::application::ports::SpaceAlert;
use crate::application::usecases::document::clean_up::CleanUpDocumentsUseCase;
use crate::application::usecases::photo::clean_up::CleanUpPhotosUseCase;
use crate::application::usecases::photo::prepare::PreparePhotoUseCase;
use crate::application::usecases::photo::watch_space::WatchPhotoSpaceUseCase;
use crate::context::PropertiesContext;
use crate::infra::database::{PostgresDocumentRepository, PostgresPhotoRepository};
use crate::infra::images::WebpPreparer;

const HOURLY: Duration = Duration::from_secs(60 * 60);
const PREPARE_INTERVAL: Duration = Duration::from_secs(2);

/// One photo at a time: the worst case found takes 551 MB of memory (`docs/delivery/decisions.md`).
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

/// Erases the files that no photo points to, also those that did not leave when their photo was erased.
pub async fn clean_up_photos(context: PropertiesContext) {
    let photos = PostgresPhotoRepository::new(context.pool, context.photo_space);
    let clean_up = CleanUpPhotosUseCase::new(Arc::new(photos), context.storage);
    loop {
        if let Err(error) = clean_up.handle().await {
            tracing::error!(%error, "photo files were not cleaned, will run again");
        }
        sleep(HOURLY).await;
    }
}

/// Erases the files of properties that nothing points to.
pub async fn clean_up_documents(context: PropertiesContext) {
    let documents = PostgresDocumentRepository::new(context.pool);
    let clean_up = CleanUpDocumentsUseCase::new(Arc::new(documents), context.storage);
    loop {
        if let Err(error) = clean_up.handle().await {
            tracing::error!(%error, "files of properties were not cleaned, will run again");
        }
        sleep(HOURLY).await;
    }
}

/// Tells the operator when the space is ending.
pub async fn watch_photo_space(context: PropertiesContext, alert: Arc<dyn SpaceAlert>) {
    let space = context.photo_space;
    let photos = PostgresPhotoRepository::new(context.pool, space.clone());
    let watch = WatchPhotoSpaceUseCase::new(Arc::new(photos), space, alert);
    loop {
        if let Err(error) = watch.handle().await {
            tracing::error!(%error, "the space of photos was not checked, will run again");
        }
        sleep(HOURLY).await;
    }
}
