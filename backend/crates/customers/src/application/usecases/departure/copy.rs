use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::PACKAGE_FOLDER;
use crate::application::repositories::traits::{
    Departed, DepartedFile, DeparturePackageRepository, FileCopy, StoredCopy,
};

/// Copies who left to a package outside the agency. The files come first, under the id of the
/// departure and not of the agency, whose cleanup and erasure never reach them.
pub struct CopyDeparturesUseCase {
    pub packages: Arc<dyn DeparturePackageRepository>,
    pub storage: Arc<dyn Storage>,
}

impl CopyDeparturesUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for departed in self.packages.waiting().await? {
            if let Err(error) = self.copy(departed, now).await {
                let departure_id = departed.departure_id;
                tracing::error!(%departure_id, %error, "a customer who left was not copied, will run again");
            }
        }
        Ok(())
    }

    async fn copy(&self, departed: Departed, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut copies = Vec::new();
        for file in self.packages.files(departed).await? {
            copies.push(self.copy_file(departed, &file).await?);
        }
        // The files of a package that was not written are leftovers for the cleanup.
        self.packages.store(departed, &copies, now).await?;
        Ok(())
    }

    async fn copy_file(
        &self,
        departed: Departed,
        file: &DepartedFile,
    ) -> Result<FileCopy, UseCaseError> {
        let Departed {
            workspace_id,
            departure_id,
            ..
        } = departed;
        let document_id = file.document_id;
        let id = Uuid::now_v7();
        let Some(bytes) = self.storage.read(workspace_id, &file.storage_key).await? else {
            tracing::error!(%departure_id, %document_id, "a file of a customer who left does not exist");
            return Ok(FileCopy {
                id,
                document_id,
                stored: None,
            });
        };
        let sha256 = digest(&SHA256, &bytes).as_ref().to_vec();
        let extension = file.storage_key.rsplit('.').next().unwrap_or_default();
        let storage_key = format!("{PACKAGE_FOLDER}/{id}.{extension}");
        self.storage
            .put(departure_id, &storage_key, bytes, &file.content_type)
            .await?;
        let written = self.storage.read(departure_id, &storage_key).await?;
        if written.is_none_or(|bytes| digest(&SHA256, &bytes).as_ref() != sha256) {
            return Err(UseCaseError::ExternalService(
                "the copy of a file is not the same".into(),
            ));
        }
        Ok(FileCopy {
            id,
            document_id,
            stored: Some(StoredCopy {
                storage_key,
                sha256,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use async_trait::async_trait;
    use shared_kernel::{InMemoryStorage, clock};

    use super::*;

    struct Packages {
        waiting: Vec<(Departed, Vec<DepartedFile>)>,
        stored: Mutex<Vec<(Departed, Vec<FileCopy>)>>,
    }

    #[async_trait]
    impl DeparturePackageRepository for Packages {
        async fn waiting(&self) -> Result<Vec<Departed>, UseCaseError> {
            Ok(self.waiting.iter().map(|(departed, _)| *departed).collect())
        }

        async fn files(&self, departed: Departed) -> Result<Vec<DepartedFile>, UseCaseError> {
            let mut waiting = self.waiting.iter();
            let found = waiting.find(|(other, _)| *other == departed);
            Ok(found.unwrap().1.clone())
        }

        async fn store(
            &self,
            departed: Departed,
            copies: &[FileCopy],
            _: OffsetDateTime,
        ) -> Result<bool, UseCaseError> {
            let mut stored = self.stored.lock().unwrap();
            stored.push((departed, copies.to_vec()));
            Ok(true)
        }

        async fn departure_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
            Ok(Vec::new())
        }

        async fn keys_in_use(&self, _: Uuid, _: &[String]) -> Result<Vec<String>, UseCaseError> {
            Ok(Vec::new())
        }
    }

    /// Loses the end of whatever is "cut".
    struct CuttingStorage(InMemoryStorage);

    #[async_trait]
    impl Storage for CuttingStorage {
        async fn put(
            &self,
            workspace_id: Uuid,
            key: &str,
            mut bytes: Vec<u8>,
            content_type: &str,
        ) -> Result<(), UseCaseError> {
            if bytes == b"cut" {
                bytes.pop();
            }
            self.0.put(workspace_id, key, bytes, content_type).await
        }

        async fn read(
            &self,
            workspace_id: Uuid,
            key: &str,
        ) -> Result<Option<Vec<u8>>, UseCaseError> {
            // The origin is whole.
            if key == "contact-documents/cut.pdf" {
                return Ok(Some(b"cut".to_vec()));
            }
            self.0.read(workspace_id, key).await
        }

        async fn presigned_get(
            &self,
            workspace_id: Uuid,
            key: &str,
            expires_in: Duration,
        ) -> Result<String, UseCaseError> {
            self.0.presigned_get(workspace_id, key, expires_in).await
        }

        async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
            self.0.delete(workspace_id, key).await
        }

        async fn list(
            &self,
            workspace_id: Uuid,
            folder: &str,
        ) -> Result<Vec<String>, UseCaseError> {
            self.0.list(workspace_id, folder).await
        }
    }

    #[tokio::test]
    async fn a_package_waits_for_its_files_and_a_missing_one_does_not_hold_the_customer() {
        let workspace_id = Uuid::now_v7();
        let departed = || Departed {
            workspace_id,
            departure_id: Uuid::now_v7(),
            contact_id: Uuid::now_v7(),
        };
        let file = |name: &str| DepartedFile {
            document_id: Uuid::now_v7(),
            storage_key: format!("contact-documents/{name}.pdf"),
            content_type: "application/pdf".into(),
        };
        let [cut, whole] = [departed(), departed()];
        let storage = CuttingStorage(InMemoryStorage::default());
        let kept = storage.put(
            workspace_id,
            "contact-documents/rg.pdf",
            b"rg".to_vec(),
            "application/pdf",
        );
        kept.await.unwrap();
        let packages = Arc::new(Packages {
            waiting: vec![
                (cut, vec![file("rg"), file("cut")]),
                (whole, vec![file("rg"), file("gone")]),
            ],
            stored: Mutex::default(),
        });
        let storage = Arc::new(storage);

        let copy = CopyDeparturesUseCase {
            packages: packages.clone(),
            storage: storage.clone(),
        };
        copy.handle(clock::now()).await.unwrap();

        let stored = packages.stored.lock().unwrap();
        let [(departed, copies)] = &stored[..] else {
            panic!("{stored:?}");
        };
        assert_eq!(*departed, whole);
        assert_eq!(copies[1].stored, None);
        let copied = copies[0].stored.as_ref().unwrap();
        assert_eq!(copied.sha256, digest(&SHA256, b"rg").as_ref());
        let key = &copied.storage_key;
        assert_eq!(*key, format!("departure-packages/{}.pdf", copies[0].id));
        assert_eq!(storage.0.get(whole.departure_id, key), Some(b"rg".to_vec()));
        assert_eq!(storage.0.get(workspace_id, key), None);
        let origin = storage.0.get(workspace_id, "contact-documents/rg.pdf");
        assert!(origin.is_some());
    }
}
