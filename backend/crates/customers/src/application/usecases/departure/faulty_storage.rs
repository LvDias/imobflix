use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use shared_kernel::{InMemoryStorage, Storage, UseCaseError};
use uuid::Uuid;

use super::copy_checked;

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Fault {
    #[default]
    None,
    /// The file is written, and the answer is an error.
    Put,
    ReadBack,
}

/// Fails only in the folder that receives, and remembers who received.
#[derive(Default)]
pub struct FaultyStorage {
    pub files: InMemoryStorage,
    pub fault: Fault,
    pub receives: Uuid,
    puts: Mutex<Vec<Uuid>>,
}

impl FaultyStorage {
    pub fn puts_in(&self, folder: Uuid) -> usize {
        let puts = self.puts.lock().unwrap();
        puts.iter().filter(|put| **put == folder).count()
    }

    fn answer(&self, folder: Uuid, fault: Fault) -> Result<(), UseCaseError> {
        if folder == self.receives && fault == self.fault {
            return Err(UseCaseError::ExternalService("no answer".into()));
        }
        Ok(())
    }
}

#[async_trait]
impl Storage for FaultyStorage {
    async fn put(
        &self,
        folder: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.puts.lock().unwrap().push(folder);
        self.files.put(folder, key, bytes, content_type).await?;
        self.answer(folder, Fault::Put)
    }

    async fn read(&self, folder: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.answer(folder, Fault::ReadBack)?;
        self.files.read(folder, key).await
    }

    async fn presigned_get(
        &self,
        folder: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.files.presigned_get(folder, key, expires_in).await
    }

    async fn delete(&self, folder: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.files.delete(folder, key).await
    }

    async fn list(&self, folder: Uuid, name: &str) -> Result<Vec<String>, UseCaseError> {
        self.files.list(folder, name).await
    }
}

#[tokio::test]
async fn a_copy_that_failed_is_not_left_behind() {
    for (fault, left) in [(Fault::None, 1), (Fault::Put, 0), (Fault::ReadBack, 0)] {
        let [from, to] = [Uuid::now_v7(), Uuid::now_v7()];
        let storage = FaultyStorage {
            fault,
            receives: to,
            ..FaultyStorage::default()
        };
        let kept = storage.put(from, "old/rg.pdf", b"rg".to_vec(), "application/pdf");
        kept.await.unwrap();
        let (from, to) = ((from, "old/rg.pdf"), (to, "new/rg.pdf"));
        let copied = copy_checked(&storage, from, to, "application/pdf", None).await;
        assert_eq!(copied.is_ok(), left == 1);
        assert_eq!(storage.puts_in(to.0), 1);
        assert_eq!(storage.files.list(to.0, "new").await.unwrap().len(), left);
        assert!(storage.files.get(from.0, from.1).is_some());
    }
}
