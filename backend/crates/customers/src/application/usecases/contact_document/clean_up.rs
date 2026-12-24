use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::delete_file;
use crate::application::repositories::traits::ContactDocumentRepository;
use crate::application::usecases::erasure;
use crate::enterprise::entities::ContactDocument;

pub const UNUSED_FILE_RETENTION: Duration = Duration::hours(12);

pub struct CleanUpContactDocumentsUseCase {
    contact_document_repository: Arc<dyn ContactDocumentRepository>,
    storage: Arc<dyn Storage>,
}

impl CleanUpContactDocumentsUseCase {
    pub fn new(
        contact_document_repository: Arc<dyn ContactDocumentRepository>,
        storage: Arc<dyn Storage>,
    ) -> Self {
        Self {
            contact_document_repository,
            storage,
        }
    }

    pub async fn handle(&self) -> Result<(), UseCaseError> {
        let sent_before = clock::now() - UNUSED_FILE_RETENTION;
        for workspace_id in self.contact_document_repository.workspace_ids().await? {
            if let Err(error) = self.clean_workspace(workspace_id, sent_before).await {
                tracing::error!(%workspace_id, %error, "contact documents were not cleaned, will run again");
            }
        }
        Ok(())
    }

    async fn clean_workspace(
        &self,
        workspace_id: Uuid,
        sent_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut keys = Vec::new();
        for folder in [ContactDocument::FOLDER, erasure::FOLDER] {
            keys.extend(self.storage.list(workspace_id, folder).await?);
        }
        keys.retain(|key| ContactDocument::sent_at(key).is_some_and(|at| at < sent_before));
        let in_use = self
            .contact_document_repository
            .keys_in_use(workspace_id, &keys)
            .await?;
        for key in keys.iter().filter(|key| !in_use.contains(key)) {
            delete_file(self.storage.as_ref(), workspace_id, key).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::InMemoryStorage;
    use uuid::{NoContext, Timestamp};

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactDocumentRepository;

    fn key(age: Duration) -> String {
        let seconds = (clock::now() - age).unix_timestamp().unsigned_abs();
        let id = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, 0));
        format!("contact-documents/{id}.pdf")
    }

    #[tokio::test]
    async fn old_unused_files_leave_and_one_workspace_that_fails_does_not_stop_the_others() {
        let [failing, workspace_id] = [Uuid::now_v7(), Uuid::now_v7()];
        let old = key(Duration::hours(13));
        let recent = key(Duration::hours(11));
        let unnamed = "contact-documents/rg.pdf".to_string();
        let profile = old.replace("contact-documents/", "profiles/");
        let unasked = old.replace("contact-documents/", "erasure-requests/");
        let storage = Arc::new(InMemoryStorage::default());
        for (workspace_id, key) in [
            (failing, &old),
            (workspace_id, &old),
            (workspace_id, &recent),
            (workspace_id, &unnamed),
            (workspace_id, &profile),
            (workspace_id, &unasked),
        ] {
            let stored = storage.put(workspace_id, key, vec![1], "application/pdf");
            stored.await.unwrap();
        }
        let repository = InMemoryContactDocumentRepository {
            contacts: vec![(failing, Uuid::now_v7()), (workspace_id, Uuid::now_v7())],
            fails_on_workspace: Some(failing),
            ..InMemoryContactDocumentRepository::default()
        };

        CleanUpContactDocumentsUseCase::new(Arc::new(repository), storage.clone())
            .handle()
            .await
            .unwrap();

        assert!(storage.get(failing, &old).is_some());
        assert!(storage.get(workspace_id, &old).is_none());
        assert!(storage.get(workspace_id, &unasked).is_none());
        for key in [&recent, &unnamed, &profile] {
            assert!(storage.get(workspace_id, key).is_some(), "{key}");
        }
    }
}
