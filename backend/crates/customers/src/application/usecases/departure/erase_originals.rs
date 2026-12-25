use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Storage, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::WaitingMailer;
use crate::application::repositories::traits::{CopyOutside, Departed, OriginalTermRepository};
use crate::application::usecases::contact_document::delete_file;

/// Turning it on never erases the customers of years in one run.
const MAX_IN_A_RUN: usize = 200;
/// Each one may take as long as the storage has to answer.
const MAX_UNREAD_IN_A_ROW: usize = 3;

/// Erases the copy of the agency 30 days after a customer left with a broker (criterion 74). It has no
/// way back: whoever cannot be found whole outside the agency stays, and the operation knows.
pub struct EraseOriginalsUseCase {
    originals: Arc<dyn OriginalTermRepository>,
    mailer: Arc<dyn WaitingMailer>,
    storage: Arc<dyn Storage>,
    /// shortcut: starting the API again reads them once more that day, keep it in the database when that is
    /// too much to read.
    told: Mutex<Option<(Date, HashSet<Departed>)>>,
}

enum Fate {
    Erased,
    InAProperty,
    Waits,
    /// Nobody could prove that there is a copy outside.
    Incomplete,
    /// The storage did not answer.
    Unread,
}

impl EraseOriginalsUseCase {
    pub fn new(
        originals: Arc<dyn OriginalTermRepository>,
        mailer: Arc<dyn WaitingMailer>,
        storage: Arc<dyn Storage>,
    ) -> Self {
        Self {
            originals,
            mailer,
            storage,
            told: Mutex::default(),
        }
    }

    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let today = clock::business_date(now);
        let mut incomplete = self.told_on(today);
        let (mut erased, mut unread, mut must_tell) = (0, 0, false);
        let mut in_a_property = 0;
        for departed in self.originals.due(now).await? {
            if erased == MAX_IN_A_RUN || unread == MAX_UNREAD_IN_A_ROW {
                break;
            }
            if incomplete.contains(&departed) {
                continue;
            }
            let departure_id = departed.departure_id;
            let contact_id = departed.contact_id;
            let fate = self.erase(departed, now).await;
            // The storage was not asked, so it says nothing of the ones before.
            if matches!(fate, Ok(Fate::InAProperty)) {
                in_a_property += 1;
                continue;
            }
            unread = if matches!(fate, Ok(Fate::Unread)) {
                unread + 1
            } else {
                0
            };
            match fate {
                Ok(Fate::Erased) => erased += 1,
                Ok(Fate::Waits | Fate::InAProperty) => {}
                Ok(Fate::Unread) => {
                    must_tell = true;
                    tracing::error!(%departure_id, %contact_id, "the copy of the agency was kept: a file outside it could not be read");
                }
                Ok(Fate::Incomplete) => {
                    must_tell = true;
                    incomplete.insert(departed);
                    tracing::error!(%departure_id, %contact_id, "the copy of the agency was kept: a file is missing outside it");
                }
                Err(error) => {
                    tracing::error!(%departure_id, %error, "the copy of the agency was not erased, will run again");
                }
            }
        }
        if in_a_property > 0 {
            tracing::info!(
                in_a_property,
                "the copy of the agency was kept for who is in a property"
            );
        }
        if unread == MAX_UNREAD_IN_A_ROW {
            tracing::error!(
                "the storage does not answer: nothing else was erased by the term, will run again"
            );
        } else {
            must_tell |= self.erase_shared_files(now).await?;
        }
        self.originals.forget_answered_contests().await?;
        if must_tell {
            self.mailer.alert_of_originals(today).await?;
            *self.told.lock().unwrap_or_else(PoisonError::into_inner) = Some((today, incomplete));
        }
        Ok(())
    }

    /// Whose files were already read and missing on this day.
    fn told_on(&self, today: Date) -> HashSet<Departed> {
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        match &*told {
            Some((day, departed)) if *day == today => departed.clone(),
            _ => HashSet::new(),
        }
    }

    /// Whether one of them was kept for being the last copy.
    async fn erase_shared_files(&self, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let (mut was_kept, mut unread) = (false, 0);
        for of in self.originals.shared_files().await? {
            let lost = match self.originals.lost_shared_files(of, now).await {
                Ok(lost) => lost,
                Err(error) => {
                    let deal_id = of.deal_id;
                    tracing::error!(%deal_id, %error, "the files of who left were not erased, will run again");
                    was_kept = true;
                    continue;
                }
            };
            let mut gone = Vec::new();
            for file in lost {
                let found = self.storage.read(of.workspace_id, &file.storage_key).await;
                unread = if found.is_err() { unread + 1 } else { 0 };
                if matches!(found, Ok(None)) {
                    gone.push(file.document_id);
                    continue;
                }
                was_kept = true;
                let document_id = file.document_id;
                tracing::error!(%document_id, "a file of who left was kept: it was decided as lost, and the agency may have it");
                if unread == MAX_UNREAD_IN_A_ROW {
                    return Ok(was_kept);
                }
            }
            match self.originals.erase_shared_files(of, &gone, now).await {
                Ok(keys) => self.delete(of.workspace_id, &keys).await,
                Err(error) => {
                    let deal_id = of.deal_id;
                    tracing::error!(%deal_id, %error, "the files of who left were not erased, will run again");
                }
            }
        }
        Ok(was_kept)
    }

    async fn erase(&self, departed: Departed, now: OffsetDateTime) -> Result<Fate, UseCaseError> {
        // Before any file is read: they would be read again each hour, for as long as the property is there.
        if self.originals.is_in_a_property(departed).await? {
            return Ok(Fate::InAProperty);
        }
        let outside = self.originals.copy_outside(departed, now).await?;
        let is_whole = match self.is_whole(departed, &outside).await {
            Ok(is_whole) => is_whole,
            Err(error) => {
                tracing::error!(%error, "a file outside the agency could not be read");
                return Ok(Fate::Unread);
            }
        };
        if !is_whole {
            // An arrival deletes the files of the package after it reads as arrived.
            let is_the_same = self.originals.copy_outside(departed, now).await? == outside;
            return Ok(if is_the_same {
                Fate::Incomplete
            } else {
                Fate::Waits
            });
        }
        let Some(keys) = self.originals.erase(departed, &outside, now).await? else {
            return Ok(Fate::Waits);
        };
        self.delete(departed.workspace_id, &keys).await;
        Ok(Fate::Erased)
    }

    /// The row says that there was a file, and only the folder says that it is still the same.
    async fn is_whole(
        &self,
        departed: Departed,
        outside: &CopyOutside,
    ) -> Result<bool, UseCaseError> {
        let folder = departed.departure_id;
        if outside.arrived_without_a_file {
            return Ok(false);
        }
        let mut lost: Vec<&String> = outside.lost_originals.iter().collect();
        for file in &outside.files {
            // Also one given up: a storage that does not answer never erases.
            let is_there = match &file.stored {
                None => false,
                Some(stored) => {
                    let found = self.storage.read(folder, &stored.storage_key).await?;
                    found.is_some_and(|bytes| {
                        digest(&SHA256, &bytes).as_ref() == stored.sha256.as_slice()
                    })
                }
            };
            if is_there {
                continue;
            }
            if !file.is_given_up {
                return Ok(false);
            }
            lost.extend(&file.lost_original);
        }
        // The decision was about the day it was made, and the original may be back since.
        for key in lost {
            let found = self.storage.read(departed.workspace_id, key).await?;
            if found.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What a failure leaves in the folder is for the cleanup.
    async fn delete(&self, workspace_id: Uuid, keys: &[String]) {
        for key in keys {
            delete_file(self.storage.as_ref(), workspace_id, key).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use async_trait::async_trait;

    use super::*;
    use crate::application::ports::{LossEmail, RequestEmail, StuckProperty, WaitingEmail};
    use crate::application::repositories::traits::{
        FileOutside, LostSharedFile, SharedFiles, StoredFile,
    };

    /// Each customer has one file, whose key says what the folder answers.
    #[derive(Default)]
    struct World {
        due: Mutex<Vec<(Departed, &'static str)>>,
        reads: Mutex<usize>,
        sweeps: Mutex<usize>,
        alerts: Mutex<Vec<Date>>,
    }

    #[async_trait]
    impl OriginalTermRepository for World {
        async fn due(&self, _: OffsetDateTime) -> Result<Vec<Departed>, UseCaseError> {
            Ok(self.due.lock().unwrap().iter().map(|(of, _)| *of).collect())
        }

        async fn is_in_a_property(&self, departed: Departed) -> Result<bool, UseCaseError> {
            let due = self.due.lock().unwrap();
            Ok(due.contains(&(departed, "in a property")))
        }

        async fn copy_outside(
            &self,
            departed: Departed,
            _: OffsetDateTime,
        ) -> Result<CopyOutside, UseCaseError> {
            let due = self.due.lock().unwrap();
            let (_, key) = due.iter().find(|(of, _)| *of == departed).unwrap();
            Ok(CopyOutside {
                files: vec![FileOutside {
                    stored: Some(StoredFile {
                        storage_key: key.trim_start_matches("given up ").into(),
                        sha256: digest(&SHA256, b"rg").as_ref().to_vec(),
                    }),
                    is_given_up: key.starts_with("given up"),
                    lost_original: None,
                }],
                arrived_without_a_file: false,
                lost_originals: Vec::new(),
            })
        }

        async fn erase(
            &self,
            departed: Departed,
            _: &CopyOutside,
            _: OffsetDateTime,
        ) -> Result<Option<Vec<String>>, UseCaseError> {
            self.due.lock().unwrap().retain(|(of, _)| *of != departed);
            Ok(Some(Vec::new()))
        }

        async fn shared_files(&self) -> Result<Vec<SharedFiles>, UseCaseError> {
            *self.sweeps.lock().unwrap() += 1;
            Ok(Vec::new())
        }

        async fn lost_shared_files(
            &self,
            _: SharedFiles,
            _: OffsetDateTime,
        ) -> Result<Vec<LostSharedFile>, UseCaseError> {
            unreachable!()
        }

        async fn erase_shared_files(
            &self,
            _: SharedFiles,
            _: &[Uuid],
            _: OffsetDateTime,
        ) -> Result<Vec<String>, UseCaseError> {
            unreachable!()
        }

        async fn forget_answered_contests(&self) -> Result<(), UseCaseError> {
            Ok(())
        }
    }

    #[async_trait]
    impl Storage for World {
        async fn put(&self, _: Uuid, _: &str, _: Vec<u8>, _: &str) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn read(&self, _: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
            *self.reads.lock().unwrap() += 1;
            match key {
                "unread" => Err(UseCaseError::ExternalService("storage".into())),
                "gone" => Ok(None),
                "changed" => Ok(Some(b"other".to_vec())),
                _ => Ok(Some(b"rg".to_vec())),
            }
        }

        async fn presigned_get(
            &self,
            _: Uuid,
            _: &str,
            _: Duration,
        ) -> Result<String, UseCaseError> {
            unreachable!()
        }

        async fn delete(&self, _: Uuid, _: &str) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn list(&self, _: Uuid, _: &str) -> Result<Vec<String>, UseCaseError> {
            unreachable!()
        }
    }

    #[async_trait]
    impl WaitingMailer for World {
        async fn tell_who_left(
            &self,
            _: Uuid,
            _: Uuid,
            _: i64,
            _: bool,
        ) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn tell_of_request(&self, _: &RequestEmail) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn send(&self, _: &WaitingEmail) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn alert(&self, _: i64) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn alert_of_requests(&self, _: Date) -> Result<(), UseCaseError> {
            unreachable!()
        }

        async fn alert_of_originals(&self, day: Date) -> Result<(), UseCaseError> {
            self.alerts.lock().unwrap().push(day);
            Ok(())
        }

        async fn alert_of_properties(
            &self,
            _: Date,
            _: &[StuckProperty],
        ) -> Result<(), UseCaseError> {
            unreachable!("it goes out with the deliveries")
        }

        async fn alert_of_loss(&self, _: &LossEmail) -> Result<(), UseCaseError> {
            unreachable!()
        }
    }

    fn of(keys: &[&'static str]) -> (Arc<World>, EraseOriginalsUseCase) {
        let departed = || Departed {
            workspace_id: Uuid::now_v7(),
            departure_id: Uuid::now_v7(),
            contact_id: Uuid::now_v7(),
        };
        let world = Arc::new(World {
            due: Mutex::new(keys.iter().map(|key| (departed(), *key)).collect()),
            ..World::default()
        });
        let originals = EraseOriginalsUseCase::new(world.clone(), world.clone(), world.clone());
        (world, originals)
    }

    #[tokio::test]
    async fn one_that_fails_stops_nobody_and_a_missing_file_is_read_once_a_day() {
        let (world, originals) = of(&["gone", "unread", "whole"]);
        let now = clock::now();
        originals.handle(now).await.unwrap();
        let left: Vec<_> = world.due.lock().unwrap().iter().map(|of| of.1).collect();
        assert_eq!(left, ["gone", "unread"]);
        assert_eq!(*world.reads.lock().unwrap(), 3);
        originals.handle(now).await.unwrap();
        assert_eq!(*world.reads.lock().unwrap(), 4, "only the unread one");
        originals.handle(now + time::Duration::DAY).await.unwrap();
        assert_eq!(*world.reads.lock().unwrap(), 6);
        let today = clock::business_date(now);
        let days = [today, today, today + time::Duration::DAY];
        assert_eq!(*world.alerts.lock().unwrap(), days);
    }

    /// And between two that could not be read, they do not hide a storage that does not answer.
    #[tokio::test]
    async fn no_file_is_read_of_who_is_in_a_property_and_the_others_go_on() {
        let mut keys = vec!["in a property"; 300];
        keys.push("whole");
        let (world, originals) = of(&keys);
        originals.handle(clock::now()).await.unwrap();
        assert_eq!(world.due.lock().unwrap().len(), 300);
        assert_eq!(*world.reads.lock().unwrap(), 1);
        assert_eq!(world.alerts.lock().unwrap().len(), 0, "nobody is missing");

        let (world, originals) = of(&["unread", "in a property"].repeat(4));
        originals.handle(clock::now()).await.unwrap();
        assert_eq!(*world.reads.lock().unwrap(), MAX_UNREAD_IN_A_ROW);
    }

    #[tokio::test]
    async fn a_file_given_up_keeps_nothing_unless_the_storage_does_not_answer() {
        let (world, originals) = of(&["given up gone", "given up changed", "given up unread"]);
        originals.handle(clock::now()).await.unwrap();
        let left: Vec<_> = world.due.lock().unwrap().iter().map(|of| of.1).collect();
        assert_eq!(left, ["given up unread"]);
    }

    #[tokio::test]
    async fn a_storage_that_does_not_answer_ends_the_run_and_the_operation_is_told() {
        let (world, originals) = of(&["unread"; 5]);
        originals.handle(clock::now()).await.unwrap();
        assert_eq!(*world.reads.lock().unwrap(), MAX_UNREAD_IN_A_ROW);
        assert_eq!(world.alerts.lock().unwrap().len(), 1);
        assert_eq!(*world.sweeps.lock().unwrap(), 0);
    }
}
