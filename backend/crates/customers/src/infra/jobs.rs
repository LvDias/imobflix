use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
use crate::context::CustomersContext;
use crate::infra::database::PostgresContactDocumentRepository;

const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub async fn clean_up(context: CustomersContext) {
    let cleanup = CleanUpContactDocumentsUseCase::new(
        Arc::new(PostgresContactDocumentRepository::new(context.pool)),
        context.storage,
    );
    loop {
        if let Err(error) = cleanup.handle().await {
            tracing::error!(%error, "contact documents were not cleaned, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
