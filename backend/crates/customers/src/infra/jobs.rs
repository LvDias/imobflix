use std::sync::Arc;
use std::time::Duration;

use shared_kernel::clock;
use tokio::time::sleep;

use crate::application::ports::OwnerNoticeMailer;
use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
use crate::application::usecases::owner_notice::send_emails::SendOwnerNoticeEmailsUseCase;
use crate::application::usecases::privacy::erase_kept_values::EraseKeptValuesUseCase;
use crate::context::CustomersContext;
use crate::infra::database::{
    PostgresContactDocumentRepository, PostgresOwnerNoticeRepository, PostgresPrivacyRepository,
};

const EMAIL_INTERVAL: Duration = Duration::from_secs(300);
const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub fn owner_notice_emails(
    context: &CustomersContext,
    mailer: Arc<dyn OwnerNoticeMailer>,
) -> SendOwnerNoticeEmailsUseCase {
    let notices =
        PostgresOwnerNoticeRepository::new(context.pool.clone(), context.encryption.clone());
    SendOwnerNoticeEmailsUseCase::new(Arc::new(notices), mailer)
}

pub async fn send_owner_notices(context: CustomersContext, mailer: Arc<dyn OwnerNoticeMailer>) {
    let emails = owner_notice_emails(&context, mailer);
    loop {
        if let Err(error) = emails.handle(clock::now()).await {
            tracing::error!(%error, "owner notices were not sent, will retry");
        }
        sleep(EMAIL_INTERVAL).await;
    }
}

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
