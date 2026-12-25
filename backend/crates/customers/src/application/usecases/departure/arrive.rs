use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::copy_checked;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{ArrivalRepository, ArrivedFile, Arriving};
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::entities::ContactDocument;

/// Delivers the packages to the individual account of who left. Who has none goes on waiting.
pub struct ArriveUseCase {
    pub arrivals: Arc<dyn ArrivalRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub storage: Arc<dyn Storage>,
}

impl ArriveUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        // Someone may have thousands of customers waiting.
        let mut accounts = HashMap::new();
        for arriving in self.arrivals.waiting().await? {
            let user_id = arriving.user_id;
            let account = match accounts.get(&user_id) {
                Some(known) => *known,
                None => {
                    let found = self.members.individual_account_of(user_id).await;
                    let account = found.unwrap_or_else(|error| {
                        tracing::error!(%user_id, %error, "the account of who left was not read, will run again");
                        None
                    });
                    accounts.insert(user_id, account);
                    account
                }
            };
            let Some(workspace_id) = account else {
                continue;
            };
            if let Err(error) = self.arrive(arriving, workspace_id, now).await {
                let departure_id = arriving.departed.departure_id;
                tracing::error!(%departure_id, %error, "a customer who left did not arrive, will run again");
            }
        }
        Ok(())
    }

    async fn arrive(
        &self,
        arriving: Arriving,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let folder = arriving.departed.departure_id;
        let mut files = Vec::new();
        for file in self.arrivals.files(arriving, now).await? {
            let document_id = Uuid::now_v7();
            let extension = file.storage_key.rsplit('.').next().unwrap_or_default();
            let storage_key = format!("{}/{document_id}.{extension}", ContactDocument::FOLDER);
            let from = (folder, file.storage_key.as_str());
            let to = (workspace_id, storage_key.as_str());
            let storage = self.storage.as_ref();
            let expected = Some(file.sha256.as_slice());
            let copied = copy_checked(storage, from, to, &file.content_type, expected).await?;
            // The package was checked: without the same file there, the customer waits whole.
            if copied.as_ref().map(|(sha256, _)| sha256.as_slice()) != expected {
                if file.is_given_up {
                    continue;
                }
                return Err(UseCaseError::ExternalService(
                    "a file of a package is not the one that was checked".into(),
                ));
            }
            files.push(ArrivedFile {
                packed_id: file.id,
                document_id,
                storage_key,
            });
        }
        let arrived = self.arrivals.arrive(arriving, workspace_id, &files, now);
        // What a failure leaves here is for the cleanup.
        for key in arrived.await? {
            delete_file(self.storage.as_ref(), folder, &key).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use aws_lc_rs::digest::{SHA256, digest};
    use shared_kernel::clock;

    use super::super::faulty_storage::FaultyStorage;
    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::traits::{Departed, PackedFile};
    use crate::enterprise::value_objects::FileType;
    use crate::test_support::member;

    const KEY: &str = "departure-packages/rg.pdf";

    struct Packages {
        waiting: Vec<(Arriving, PackedFile)>,
        arrived: Mutex<Vec<(Uuid, Uuid, Vec<ArrivedFile>)>>,
    }

    #[async_trait]
    impl ArrivalRepository for Packages {
        async fn waiting(&self) -> Result<Vec<Arriving>, UseCaseError> {
            Ok(self.waiting.iter().map(|(arriving, _)| *arriving).collect())
        }

        async fn files(
            &self,
            arriving: Arriving,
            _: OffsetDateTime,
        ) -> Result<Vec<PackedFile>, UseCaseError> {
            let mut waiting = self.waiting.iter();
            let found = waiting.find(|(other, _)| *other == arriving);
            Ok(vec![found.unwrap().1.clone()])
        }

        async fn arrive(
            &self,
            arriving: Arriving,
            workspace_id: Uuid,
            files: &[ArrivedFile],
            _: OffsetDateTime,
        ) -> Result<Vec<String>, UseCaseError> {
            let mut arrived = self.arrived.lock().unwrap();
            arrived.push((arriving.package_id, workspace_id, files.to_vec()));
            Ok(vec![KEY.into()])
        }
    }

    #[tokio::test]
    async fn only_a_whole_package_of_who_has_an_individual_account_arrives() {
        let account = Uuid::now_v7();
        let mut owner = member("Bia Inventada", true);
        owner.is_owner = true;
        let mut guest = member("Caio Inventado", true);
        guest.is_in_agency = true;
        let members = InMemoryMemberDirectory::default()
            .with(account, owner.clone())
            .with(Uuid::now_v7(), guest.clone());
        let storage = FaultyStorage::default();
        let mut waiting = Vec::new();
        for (user_id, checked, is_given_up) in [
            (owner.user_id, &b"rg"[..], false),
            (owner.user_id, b"another", false),
            (guest.user_id, b"rg", false),
            (owner.user_id, b"another", true),
        ] {
            let arriving = Arriving {
                package_id: Uuid::now_v7(),
                departed: Departed {
                    workspace_id: Uuid::now_v7(),
                    departure_id: Uuid::now_v7(),
                    contact_id: Uuid::now_v7(),
                },
                user_id,
            };
            let file = PackedFile {
                id: Uuid::now_v7(),
                storage_key: KEY.into(),
                content_type: FileType::Pdf.as_str().into(),
                sha256: digest(&SHA256, checked).as_ref().to_vec(),
                is_given_up,
            };
            let folder = arriving.departed.departure_id;
            let kept = storage.put(folder, KEY, b"rg".to_vec(), &file.content_type);
            kept.await.unwrap();
            waiting.push((arriving, file));
        }
        let [whole, damaged, without_account] = [0, 1, 2].map(|index: usize| waiting[index].0);
        let arrivals = Arc::new(Packages {
            waiting,
            arrived: Mutex::default(),
        });
        let storage = Arc::new(storage);
        let members = Arc::new(members);

        let arrive = ArriveUseCase {
            arrivals: arrivals.clone(),
            members: members.clone(),
            storage: storage.clone(),
        };
        arrive.handle(clock::now()).await.unwrap();
        assert_eq!(members.accounts_read(), 2, "once for each person");

        let there = storage.list(account, ContactDocument::FOLDER).await;
        let arrived = arrivals.arrived.lock().unwrap();
        let [(package_id, workspace_id, files), (_, _, without_it)] = &arrived[..] else {
            panic!("{arrived:?}");
        };
        assert_eq!((*package_id, *workspace_id), (whole.package_id, account));
        assert!(without_it.is_empty(), "a changed file never arrives");
        assert_eq!(there.unwrap().len(), 1);
        assert_eq!(storage.puts_in(account), 1, "a changed file is not written");
        let key = &files[0].storage_key;
        assert_eq!(
            *key,
            format!("contact-documents/{}.pdf", files[0].document_id)
        );
        assert_eq!(storage.files.get(account, key), Some(b"rg".to_vec()));
        let left = |arriving: Arriving| storage.files.get(arriving.departed.departure_id, KEY);
        assert_eq!(left(whole), None);
        assert!(left(damaged).is_some() && left(without_account).is_some());
    }
}
