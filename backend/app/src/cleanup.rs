use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use auth::AuthContext;
use customers::CustomersContext;
use properties::PropertiesContext;
use shared_kernel::{Storage, UseCaseError};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::photo_space::OperatorAlert;
use crate::routines;

/// The storage of the cleanups. The database already says that these files were erased, so this tells the operation of
/// what fails twice in a row. A round tries each path once, and the next one is an hour later for the files of
/// properties and 6 hours later for the others: the backup of each day pauses the storage for some minutes, and that is
/// not a file that never goes.
pub struct CleanupStorage {
    storage: Arc<dyn Storage>,
    alert: Arc<OperatorAlert>,
    /// The paths that failed the last time.
    failing: Mutex<HashSet<String>>,
}

impl CleanupStorage {
    pub fn new(storage: Arc<dyn Storage>, alert: Arc<OperatorAlert>) -> Self {
        Self {
            storage,
            alert,
            failing: Mutex::default(),
        }
    }

    fn failing(&self) -> MutexGuard<'_, HashSet<String>> {
        self.failing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts over when it answers true, so that a thousand files are one attempt to send the e-mail in each round.
    fn failed_before(&self, path: String) -> bool {
        let mut failing = self.failing();
        let failed_before = !failing.insert(path);
        if failed_before {
            failing.clear();
        }
        failed_before
    }

    async fn watch<T>(
        &self,
        owner: Uuid,
        path: &str,
        result: Result<T, UseCaseError>,
    ) -> Result<T, UseCaseError> {
        let path = format!("{owner}/{path}");
        let Err(error) = &result else {
            self.failing().remove(&path);
            return result;
        };
        tracing::error!(folder = %owner, %error, "the cleanup could not erase a file, will try again");
        if self.failed_before(path)
            && let Err(error) = self.alert.files_not_erased().await
        {
            tracing::error!(%error, "the operation was not told of the files that were not erased, will retry");
        }
        result
    }
}

#[async_trait]
impl Storage for CleanupStorage {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.storage
            .put(workspace_id, key, bytes, content_type)
            .await
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.storage.read(workspace_id, key).await
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.storage
            .presigned_get(workspace_id, key, expires_in)
            .await
    }

    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        let deleted = self.storage.delete(workspace_id, key).await;
        self.watch(workspace_id, key, deleted).await
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        let listed = self.storage.list(workspace_id, folder).await;
        self.watch(workspace_id, folder, listed).await
    }
}

/// Every routine that erases the files that nothing points to.
pub fn start(
    storage: Arc<CleanupStorage>,
    auth: &AuthContext,
    customers: &CustomersContext,
    properties: &PropertiesContext,
) -> [JoinHandle<()>; 4] {
    let alert = &storage.alert.clone();
    let auth = auth.clone().with_storage(storage.clone());
    let customers = CustomersContext {
        storage: storage.clone(),
        ..customers.clone()
    };
    let properties = PropertiesContext {
        storage,
        ..properties.clone()
    };
    [
        routines::start("cleanup of profiles", alert, auth, auth::clean_up),
        routines::start(
            "cleanup of customers",
            alert,
            customers,
            customers::clean_up,
        ),
        routines::start(
            "cleanup of photos",
            alert,
            properties.clone(),
            properties::clean_up_photos,
        ),
        routines::start(
            "cleanup of files of properties",
            alert,
            properties,
            properties::clean_up_documents,
        ),
    ]
}
