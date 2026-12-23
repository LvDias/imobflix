use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
use crate::application::usecases::privacy::erase_kept_values::EraseKeptValuesUseCase;
use crate::context::CustomersContext;
use crate::infra::database::{PostgresContactDocumentRepository, PostgresPrivacyRepository};

const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub async fn clean_up(context: CustomersContext) {
    let kept_values = EraseKeptValuesUseCase::new(Arc::new(PostgresPrivacyRepository::new(
        context.pool.clone(),
        context.encryption,
    )));
    let cleanup = CleanUpContactDocumentsUseCase::new(
        Arc::new(PostgresContactDocumentRepository::new(context.pool)),
        context.storage,
    );
    loop {
        if let Err(error) = cleanup.handle().await {
            tracing::error!(%error, "contact documents were not cleaned, will run again");
        }
        if let Err(error) = kept_values.handle().await {
            tracing::error!(%error, "kept values were not erased, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
