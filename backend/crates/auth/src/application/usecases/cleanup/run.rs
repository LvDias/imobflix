use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::CleanupRepository;
use crate::enterprise::entities::{AccountExport, PREVIOUS_EMAIL_LIFETIME, Session, StoredFile};

const RATE_LIMIT_RETENTION: Duration = Duration::days(2);
const CONTACT_CHANGE_RETENTION: Duration = Duration::DAY;
const UNUSED_FILE_RETENTION: Duration = Duration::DAY;
const PROFILE_FILES: &str = "profiles";
/// Longer than any of them lives: only one that no row knows is that old, as after a restore of the database.
const ACCOUNT_EXPORT_RETENTION: Duration = Duration::days(2);

pub struct RunCleanupUseCase {
    pub cleanup_repository: Arc<dyn CleanupRepository>,
    pub storage: Arc<dyn Storage>,
    pub person_event_retention: Option<Duration>,
}

impl RunCleanupUseCase {
    pub async fn handle(&self) {
        let now = clock::now();
        let repository = &self.cleanup_repository;
        let (
            rate_limits,
            sessions,
            recovery_links,
            contact_changes,
            previous_emails,
            person_events,
            files,
            account_exports,
        ) = tokio::join!(
            repository.delete_rate_limits(now - RATE_LIMIT_RETENTION),
            repository.delete_sessions(Session::idle_cutoff(now)),
            repository.delete_recovery_links(now),
            repository.delete_contact_changes(now - CONTACT_CHANGE_RETENTION),
            repository.delete_previous_emails(now - PREVIOUS_EMAIL_LIFETIME),
            self.delete_person_events(now),
            self.delete_unused_files(now - UNUSED_FILE_RETENTION),
            self.delete_forgotten_exports(now - ACCOUNT_EXPORT_RETENTION),
        );
        for (target, result) in [
            ("rate_limits", rate_limits),
            ("sessions", sessions),
            ("recovery_links", recovery_links),
            ("contact_changes", contact_changes),
            ("previous_emails", previous_emails),
            ("person_events", person_events),
            ("profile_files", files),
            ("account_exports", account_exports),
        ] {
            if let Err(error) = result {
                tracing::error!(target, %error, "cleanup failed, will run again");
            }
        }
    }

    async fn delete_person_events(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        match self.person_event_retention {
            Some(retention) => {
                self.cleanup_repository
                    .delete_person_events(now - retention)
                    .await
            }
            None => Ok(()),
        }
    }

    async fn delete_forgotten_exports(
        &self,
        asked_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        for workspace_id in self.cleanup_repository.workspace_ids().await? {
            let folder = AccountExport::FOLDER;
            let keys = match self.storage.list(workspace_id, folder).await {
                Ok(keys) => keys,
                Err(error) => {
                    tracing::error!(%workspace_id, %error, "the files of the whole account were not cleaned, will run again");
                    continue;
                }
            };
            for key in keys {
                if uploaded_at(&key).is_some_and(|at| at < asked_before) {
                    self.delete_file(&StoredFile { workspace_id, key }).await;
                }
            }
        }
        Ok(())
    }

    async fn delete_unused_files(
        &self,
        uploaded_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let in_use = self.cleanup_repository.profile_files_in_use().await?;
        for workspace_id in self.cleanup_repository.workspace_ids().await? {
            // One account whose folder does not open never keeps the files of the others.
            let keys = match self.storage.list(workspace_id, PROFILE_FILES).await {
                Ok(keys) => keys,
                Err(error) => {
                    tracing::error!(%workspace_id, %error, "the profile files of an account were not cleaned, will run again");
                    continue;
                }
            };
            for key in keys {
                let file = StoredFile { workspace_id, key };
                let is_old = uploaded_at(&file.key).is_some_and(|at| at < uploaded_before);
                if is_old && !in_use.contains(&file) {
                    self.delete_file(&file).await;
                }
            }
        }
        Ok(())
    }

    async fn delete_file(&self, file: &StoredFile) {
        let deleted = self.storage.delete(file.workspace_id, &file.key).await;
        if let Err(error) = deleted {
            tracing::warn!(workspace_id = %file.workspace_id, key = %file.key, %error, "a file that nobody uses was not deleted");
        }
    }
}

fn uploaded_at(key: &str) -> Option<OffsetDateTime> {
    let (name, _extension) = key.rsplit_once('.')?;
    let id = Uuid::parse_str(name.get(name.len().checked_sub(36)?..)?).ok()?;
    let (seconds, _) = id.get_timestamp()?.to_unix();
    OffsetDateTime::from_unix_timestamp(i64::try_from(seconds).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use async_trait::async_trait;
    use shared_kernel::InMemoryStorage;
    use uuid::{NoContext, Timestamp};

    use super::*;
    use crate::application::repositories::fakes::InMemoryCleanupRepository;

    fn key(owner: Uuid, age: Duration) -> String {
        let seconds = (clock::now() - age).unix_timestamp().unsigned_abs();
        let id = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, 0));
        format!("profiles/{owner}/photo-{id}.jpg")
    }

    #[tokio::test]
    async fn only_old_profile_files_nobody_uses_are_deleted() {
        let [workspace_id, other, owner] = [(); 3].map(|()| Uuid::now_v7());
        let old = Duration::hours(25);
        let used = key(owner, old);
        let same_key_elsewhere = used.clone();
        let unused = key(owner, old);
        let recent = key(owner, Duration::hours(23));
        let unnamed = format!("profiles/{owner}/photo.jpg");
        let property = key(owner, old).replace("profiles/", "properties/");
        let storage = Arc::new(InMemoryStorage::default());
        for (workspace_id, key) in [
            (workspace_id, &used),
            (workspace_id, &unused),
            (workspace_id, &recent),
            (workspace_id, &unnamed),
            (workspace_id, &property),
            (other, &same_key_elsewhere),
        ] {
            let stored = storage.put(workspace_id, key, vec![1], "image/jpeg");
            stored.await.unwrap();
        }
        let repository = Arc::new(InMemoryCleanupRepository {
            workspace_ids: vec![workspace_id, other],
            files_in_use: HashSet::from([StoredFile {
                workspace_id,
                key: used.clone(),
            }]),
            ..InMemoryCleanupRepository::default()
        });
        let use_case = RunCleanupUseCase {
            cleanup_repository: repository.clone(),
            storage: storage.clone(),
            person_event_retention: None,
        };

        use_case.handle().await;

        let kept_for_good = repository.cutoffs.lock().unwrap();
        assert!(
            kept_for_good
                .iter()
                .all(|(table, _)| *table != "person_events")
        );
        for key in [&used, &recent, &unnamed, &property] {
            assert!(storage.get(workspace_id, key).is_some(), "{key}");
        }
        assert!(storage.get(workspace_id, &unused).is_none());
        assert!(storage.get(other, &same_key_elsewhere).is_none());
    }

    #[tokio::test]
    async fn only_a_file_of_the_whole_account_that_outlived_its_row_is_deleted() {
        let workspace_id = Uuid::now_v7();
        let of = |age| {
            let owner = Uuid::now_v7();
            key(owner, age).replace(&format!("profiles/{owner}/photo-"), "account-exports/")
        };
        let [forgotten, live] = [Duration::hours(49), Duration::hours(47)].map(of);
        let storage = Arc::new(InMemoryStorage::default());
        for key in [&forgotten, &live] {
            let stored = storage.put(workspace_id, key, vec![1], "application/zip");
            stored.await.unwrap();
        }
        let use_case = RunCleanupUseCase {
            cleanup_repository: Arc::new(InMemoryCleanupRepository {
                workspace_ids: vec![workspace_id],
                ..InMemoryCleanupRepository::default()
            }),
            storage: storage.clone(),
            person_event_retention: None,
        };

        use_case.handle().await;

        assert!(storage.get(workspace_id, &forgotten).is_none());
        assert!(storage.get(workspace_id, &live).is_some());
    }

    /// The folder of one account never opens.
    struct ClosedFor(Uuid, InMemoryStorage);

    #[async_trait]
    impl Storage for ClosedFor {
        async fn put(
            &self,
            workspace_id: Uuid,
            key: &str,
            bytes: Vec<u8>,
            content_type: &str,
        ) -> Result<(), UseCaseError> {
            self.1.put(workspace_id, key, bytes, content_type).await
        }

        async fn read(
            &self,
            workspace_id: Uuid,
            key: &str,
        ) -> Result<Option<Vec<u8>>, UseCaseError> {
            self.1.read(workspace_id, key).await
        }

        async fn presigned_get(
            &self,
            workspace_id: Uuid,
            key: &str,
            expires_in: std::time::Duration,
        ) -> Result<String, UseCaseError> {
            self.1.presigned_get(workspace_id, key, expires_in).await
        }

        async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
            self.1.delete(workspace_id, key).await
        }

        async fn list(
            &self,
            workspace_id: Uuid,
            folder: &str,
        ) -> Result<Vec<String>, UseCaseError> {
            if workspace_id == self.0 {
                return Err(UseCaseError::ExternalService("no answer".into()));
            }
            self.1.list(workspace_id, folder).await
        }
    }

    #[tokio::test]
    async fn an_account_whose_folder_does_not_open_does_not_stop_the_next_one() {
        let [closed, next, owner] = [(); 3].map(|()| Uuid::now_v7());
        let unused = key(owner, Duration::hours(25));
        let storage = Arc::new(ClosedFor(closed, InMemoryStorage::default()));
        for workspace_id in [closed, next] {
            let stored = storage.put(workspace_id, &unused, vec![1], "image/jpeg");
            stored.await.unwrap();
        }
        let use_case = RunCleanupUseCase {
            cleanup_repository: Arc::new(InMemoryCleanupRepository {
                workspace_ids: vec![closed, next],
                ..InMemoryCleanupRepository::default()
            }),
            storage: storage.clone(),
            person_event_retention: None,
        };

        use_case.handle().await;

        assert!(storage.1.get(closed, &unused).is_some());
        assert!(storage.1.get(next, &unused).is_none());
    }

    #[tokio::test]
    async fn each_table_has_its_retention_and_one_failure_does_not_stop_the_others() {
        let repository = Arc::new(InMemoryCleanupRepository {
            fails_on_rate_limits: true,
            ..InMemoryCleanupRepository::default()
        });
        let use_case = RunCleanupUseCase {
            cleanup_repository: repository.clone(),
            storage: Arc::new(InMemoryStorage::default()),
            person_event_retention: Some(Duration::days(180)),
        };

        use_case.handle().await;

        let days: Vec<(&str, i64)> = repository
            .cutoffs
            .lock()
            .unwrap()
            .iter()
            .map(|(table, cutoff)| (*table, (clock::now() - *cutoff).whole_days()))
            .collect();
        assert_eq!(
            days,
            [
                ("sessions", 30),
                ("recovery_links", 0),
                ("contact_changes", 1),
                ("previous_emails", 7),
                ("person_events", 180)
            ]
        );
    }
}
