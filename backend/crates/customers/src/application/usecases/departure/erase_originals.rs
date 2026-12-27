use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Storage, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::WaitingMailer;
use crate::application::repositories::traits::{
    CopyOutside, Departed, KeptOriginals, OriginalTermRepository, PropertyToCopy,
};

/// Turning it on never erases the customers of years in one run.
const MAX_IN_A_RUN: usize = 200;
/// Each one may take as long as the storage has to answer.
const MAX_UNREAD_IN_A_ROW: usize = 3;
const MAX_UNDELETED_IN_A_ROW: usize = 3;

/// What was already read and missing on a day.
#[derive(Default, Clone)]
struct Incomplete {
    customers: HashSet<Departed>,
    properties: HashSet<PropertyToCopy>,
}

/// Erases the copy of the agency 30 days after a property or a customer left with a broker (criterion 74). It has no
/// way back: what cannot be found whole outside the agency stays, and the operation knows. The properties go first,
/// because one that is still there keeps the customers in it.
pub struct EraseOriginalsUseCase {
    originals: Arc<dyn OriginalTermRepository>,
    mailer: Arc<dyn WaitingMailer>,
    storage: Arc<dyn Storage>,
    /// shortcut: starting the API again reads them once more that day, keep it in the database when that is
    /// too much to read.
    told: Mutex<Option<(Date, Incomplete)>>,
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
        let mut must_tell = false;
        let run = self.run(now, &mut incomplete, &mut must_tell).await;
        // Whatever ended the run, the operation is told first of what stayed.
        if let Err(error) = &run {
            must_tell = true;
            tracing::error!(%error, "the copy of the agency was kept: the run ended before its end, will run again");
        }
        if must_tell {
            let alert = self.mailer.alert_of_originals(today).await;
            if alert.is_ok() {
                *self.told.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((today, incomplete));
            }
            return run.and(alert);
        }
        run
    }

    async fn run(
        &self,
        now: OffsetDateTime,
        incomplete: &mut Incomplete,
        must_tell: &mut bool,
    ) -> Result<(), UseCaseError> {
        let mut unread = self
            .erase_properties(now, &mut incomplete.properties, must_tell)
            .await?;
        // The storage that does not answer for the properties is the one of the customers.
        let due = if unread == MAX_UNREAD_IN_A_ROW {
            Vec::new()
        } else {
            unread = 0;
            self.originals.due(now).await?
        };
        let mut erased = 0;
        let mut in_a_property = 0;
        // As with the properties: an error of the database ends the customers of this run, and not the shared files.
        let mut failed = 0;
        for departed in due {
            if erased == MAX_IN_A_RUN || failed == MAX_UNREAD_IN_A_ROW {
                break;
            }
            if incomplete.customers.contains(&departed) {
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
            failed = if matches!(fate, Ok(Fate::Unread) | Err(_)) {
                failed + 1
            } else {
                0
            };
            unread = if matches!(fate, Ok(Fate::Unread)) {
                unread + 1
            } else {
                0
            };
            match fate {
                Ok(Fate::Erased) => erased += 1,
                Ok(Fate::Waits | Fate::InAProperty) => {}
                Ok(Fate::Unread) => {
                    *must_tell = true;
                    tracing::error!(%departure_id, %contact_id, "the copy of the agency was kept: a file outside it could not be read");
                }
                Ok(Fate::Incomplete) => {
                    *must_tell = true;
                    incomplete.customers.insert(departed);
                    tracing::error!(%departure_id, %contact_id, "the copy of the agency was kept: a file is missing outside it");
                }
                Err(error) => {
                    *must_tell = true;
                    tracing::error!(%departure_id, %contact_id, %error, "the copy of the agency was kept: the customer was not erased, will run again");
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
            *must_tell |= self.erase_shared_files(now).await?;
        }
        self.originals.forget_answered_contests().await
    }

    /// How many of the last ones could not be read.
    async fn erase_properties(
        &self,
        now: OffsetDateTime,
        incomplete: &mut HashSet<PropertyToCopy>,
        must_tell: &mut bool,
    ) -> Result<usize, UseCaseError> {
        let (mut erased, mut unread) = (0, 0);
        // An error of the database ends the properties of this run, and says nothing of the storage of the customers.
        let mut failed = 0;
        for property in self.originals.properties_due(now).await? {
            if erased == MAX_IN_A_RUN || failed == MAX_UNREAD_IN_A_ROW {
                break;
            }
            if incomplete.contains(&property) {
                continue;
            }
            let (departure_id, property_id) = (property.departure_id, property.property_id);
            let fate = self.erase_property(&property, now).await;
            failed = if matches!(fate, Ok(Fate::Unread) | Err(_)) {
                failed + 1
            } else {
                0
            };
            unread = if matches!(fate, Ok(Fate::Unread)) {
                unread + 1
            } else {
                0
            };
            match fate {
                Ok(Fate::Erased) => erased += 1,
                Ok(Fate::Waits | Fate::InAProperty) => {}
                Ok(Fate::Unread) => {
                    *must_tell = true;
                    tracing::error!(%departure_id, %property_id, "the copy of the agency was kept: a file of the property could not be read");
                }
                Ok(Fate::Incomplete) => {
                    *must_tell = true;
                    incomplete.insert(property);
                    tracing::error!(%departure_id, %property_id, "the copy of the agency was kept: a file of the property is missing outside it");
                }
                Err(error) => {
                    *must_tell = true;
                    tracing::error!(%departure_id, %property_id, %error, "the copy of the agency was kept: the property was not erased, will run again");
                }
            }
        }
        // Only for the log.
        match self.originals.kept_properties(now).await {
            Ok(kept) if kept == KeptOriginals::default() => {}
            Ok(kept) => {
                let (removed, emptied, whole) = (kept.removed, kept.emptied, kept.whole);
                tracing::info!(
                    removed,
                    emptied,
                    whole,
                    "properties without a copy stay after the term: removed before leaving, emptied with a rental, and whole"
                );
            }
            Err(error) => {
                tracing::error!(%error, "the properties without a copy were not counted, will run again");
            }
        }
        Ok(unread)
    }

    async fn erase_property(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<Fate, UseCaseError> {
        let folders = (property.departure_id, property.workspace_id);
        let outside = self.originals.property_outside(property, now).await?;
        let is_whole = match self.is_whole(folders, &outside).await {
            Ok(is_whole) => is_whole,
            Err(error) => {
                tracing::error!(%error, "a file of a property could not be read");
                return Ok(Fate::Unread);
            }
        };
        if !is_whole {
            let is_the_same = self.originals.property_outside(property, now).await? == outside;
            return Ok(if is_the_same {
                Fate::Incomplete
            } else {
                Fate::Waits
            });
        }
        let erased = self.originals.erase_property(property, &outside, now);
        let Some(keys) = erased.await? else {
            return Ok(Fate::Waits);
        };
        self.delete(property.workspace_id, &keys).await;
        Ok(Fate::Erased)
    }

    /// What was already read and missing on this day.
    fn told_on(&self, today: Date) -> Incomplete {
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        match &*told {
            Some((day, incomplete)) if *day == today => incomplete.clone(),
            _ => Incomplete::default(),
        }
    }

    /// Whether one of them was kept, for being the last copy or for an error.
    async fn erase_shared_files(&self, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let (mut was_kept, mut unread) = (false, 0);
        for of in self.originals.shared_files().await? {
            let lost = match self.originals.lost_shared_files(of, now).await {
                Ok(lost) => lost,
                Err(error) => {
                    let deal_id = of.deal_id;
                    tracing::error!(%deal_id, %error, "the copy of the agency was kept: the files of who left were not erased, will run again");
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
                tracing::error!(%document_id, "the copy of the agency was kept: a file of who left was decided as lost, and the agency may have it");
                if unread == MAX_UNREAD_IN_A_ROW {
                    return Ok(was_kept);
                }
            }
            match self.originals.erase_shared_files(of, &gone, now).await {
                Ok(keys) => self.delete(of.workspace_id, &keys).await,
                Err(error) => {
                    let deal_id = of.deal_id;
                    tracing::error!(%deal_id, %error, "the copy of the agency was kept: the files of who left were not erased, will run again");
                    was_kept = true;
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
        let is_whole = match self
            .is_whole((departed.departure_id, departed.workspace_id), &outside)
            .await
        {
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

    /// The row says that there was a file, and only the folder says that it is still the same. The folders are the one
    /// of the departure and the one of the agency.
    async fn is_whole(
        &self,
        (folder, agency): (Uuid, Uuid),
        outside: &CopyOutside,
    ) -> Result<bool, UseCaseError> {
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
            let found = self.storage.read(agency, key).await?;
            if found.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What a failure leaves in the folder is for the cleanup, also what was not tried: each one may take as long as
    /// the storage has to answer, and a property has hundreds.
    async fn delete(&self, workspace_id: Uuid, keys: &[String]) {
        let mut failed = 0;
        for key in keys {
            if failed == MAX_UNDELETED_IN_A_ROW {
                tracing::error!(folder = %workspace_id, "the storage does not delete: the other files are for the cleanup");
                break;
            }
            failed = match self.storage.delete(workspace_id, key).await {
                Ok(()) => 0,
                Err(error) => {
                    tracing::warn!(folder = %workspace_id, %error, "a file was not deleted, will try again");
                    failed + 1
                }
            };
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
        properties: Mutex<Vec<(PropertyToCopy, &'static str)>>,
        reads: Mutex<usize>,
        sweeps: Mutex<usize>,
        alerts: Mutex<Vec<Date>>,
        /// Of each property that is erased.
        keys: Mutex<Vec<String>>,
        deletes: Mutex<usize>,
        cannot_count: Mutex<bool>,
        /// The step that the database refuses.
        refused: Mutex<&'static str>,
        shared: Mutex<Vec<SharedFiles>>,
    }

    impl World {
        fn step(&self, step: &str) -> Result<(), UseCaseError> {
            if *self.refused.lock().unwrap() == step {
                return Err(UseCaseError::ExternalService(step.into()));
            }
            Ok(())
        }
    }

    fn outside(key: &str) -> CopyOutside {
        CopyOutside {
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
        }
    }

    #[async_trait]
    impl OriginalTermRepository for World {
        async fn due(&self, _: OffsetDateTime) -> Result<Vec<Departed>, UseCaseError> {
            self.step("due")?;
            Ok(self.due.lock().unwrap().iter().map(|(of, _)| *of).collect())
        }

        async fn is_in_a_property(&self, departed: Departed) -> Result<bool, UseCaseError> {
            let due = self.due.lock().unwrap();
            let is_in_one_due = due.contains(&(departed, "in one due"))
                && !self.properties.lock().unwrap().is_empty();
            Ok(is_in_one_due || due.contains(&(departed, "in a property")))
        }

        async fn copy_outside(
            &self,
            departed: Departed,
            _: OffsetDateTime,
        ) -> Result<CopyOutside, UseCaseError> {
            let due = self.due.lock().unwrap();
            let (_, key) = due.iter().find(|(of, _)| *of == departed).unwrap();
            Ok(outside(key))
        }

        async fn properties_due(
            &self,
            _: OffsetDateTime,
        ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
            let due = self.properties.lock().unwrap();
            Ok(due.iter().map(|(of, _)| *of).collect())
        }

        async fn property_outside(
            &self,
            property: &PropertyToCopy,
            _: OffsetDateTime,
        ) -> Result<CopyOutside, UseCaseError> {
            let due = self.properties.lock().unwrap();
            let (_, key) = due.iter().find(|(of, _)| of == property).unwrap();
            Ok(outside(key))
        }

        async fn erase_property(
            &self,
            property: &PropertyToCopy,
            _: &CopyOutside,
            _: OffsetDateTime,
        ) -> Result<Option<Vec<String>>, UseCaseError> {
            let mut due = self.properties.lock().unwrap();
            if due.contains(&(*property, "refused")) {
                return Err(UseCaseError::ExternalService("database".into()));
            }
            due.retain(|(of, _)| of != property);
            Ok(Some(self.keys.lock().unwrap().clone()))
        }

        async fn kept_properties(&self, _: OffsetDateTime) -> Result<KeptOriginals, UseCaseError> {
            if *self.cannot_count.lock().unwrap() {
                return Err(UseCaseError::ExternalService("database".into()));
            }
            Ok(KeptOriginals::default())
        }

        async fn erase(
            &self,
            departed: Departed,
            _: &CopyOutside,
            _: OffsetDateTime,
        ) -> Result<Option<Vec<String>>, UseCaseError> {
            let mut due = self.due.lock().unwrap();
            if due.contains(&(departed, "refused")) {
                return Err(UseCaseError::ExternalService("database".into()));
            }
            due.retain(|(of, _)| *of != departed);
            Ok(Some(Vec::new()))
        }

        async fn shared_files(&self) -> Result<Vec<SharedFiles>, UseCaseError> {
            *self.sweeps.lock().unwrap() += 1;
            self.step("shared files")?;
            Ok(self.shared.lock().unwrap().clone())
        }

        async fn lost_shared_files(
            &self,
            _: SharedFiles,
            _: OffsetDateTime,
        ) -> Result<Vec<LostSharedFile>, UseCaseError> {
            Ok(Vec::new())
        }

        async fn erase_shared_files(
            &self,
            _: SharedFiles,
            _: &[Uuid],
            _: OffsetDateTime,
        ) -> Result<Vec<String>, UseCaseError> {
            self.step("one of the shared files")?;
            Ok(Vec::new())
        }

        async fn forget_answered_contests(&self) -> Result<(), UseCaseError> {
            self.step("contests")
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

        async fn delete(&self, _: Uuid, key: &str) -> Result<(), UseCaseError> {
            *self.deletes.lock().unwrap() += 1;
            match key {
                "stuck" => Err(UseCaseError::ExternalService("storage".into())),
                _ => Ok(()),
            }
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
            _: Option<Date>,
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

    fn with_properties(
        keys: &[&'static str],
        properties: &[&'static str],
    ) -> (Arc<World>, EraseOriginalsUseCase) {
        let (world, originals) = of(keys);
        let left = |key: &&'static str| {
            let property = PropertyToCopy {
                workspace_id: Uuid::now_v7(),
                departure_id: Uuid::now_v7(),
                property_id: Uuid::now_v7(),
                has_rental_in_force: false,
            };
            (property, *key)
        };
        *world.properties.lock().unwrap() = properties.iter().map(left).collect();
        (world, originals)
    }

    #[tokio::test]
    async fn the_properties_go_first_and_let_go_of_who_is_in_them() {
        let (world, originals) = with_properties(&["in one due"], &["whole"]);
        originals.handle(clock::now()).await.unwrap();
        assert!(world.properties.lock().unwrap().is_empty());
        assert!(world.due.lock().unwrap().is_empty(), "in the same run");
        assert!(world.alerts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_property_with_a_missing_or_changed_file_stays_and_is_read_once_a_day() {
        let (world, originals) = with_properties(&["whole"], &["gone", "changed", "whole"]);
        let now = clock::now();
        for reads in [4, 4] {
            originals.handle(now).await.unwrap();
            assert_eq!(*world.reads.lock().unwrap(), reads);
        }
        let left: Vec<_> = world
            .properties
            .lock()
            .unwrap()
            .iter()
            .map(|of| of.1)
            .collect();
        assert_eq!(left, ["gone", "changed"]);
        assert!(world.due.lock().unwrap().is_empty());
        assert_eq!(world.alerts.lock().unwrap().len(), 1);
        originals.handle(now + time::Duration::DAY).await.unwrap();
        assert_eq!(*world.reads.lock().unwrap(), 6);
    }

    #[tokio::test]
    async fn a_storage_that_does_not_answer_for_the_properties_is_not_asked_of_the_customers() {
        let (world, originals) = with_properties(&["whole"], &["unread"; 5]);
        originals.handle(clock::now()).await.unwrap();
        assert_eq!(*world.reads.lock().unwrap(), MAX_UNREAD_IN_A_ROW);
        assert_eq!(world.due.lock().unwrap().len(), 1);
        assert_eq!(world.alerts.lock().unwrap().len(), 1);
        assert_eq!(*world.sweeps.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn properties_that_the_database_refuses_are_told_and_do_not_stop_the_customers() {
        let (world, originals) = with_properties(&["whole"], &["refused"; 5]);
        originals.handle(clock::now()).await.unwrap();
        assert_eq!(world.properties.lock().unwrap().len(), 5);
        assert_eq!(*world.reads.lock().unwrap(), MAX_UNREAD_IN_A_ROW + 1);
        assert!(world.due.lock().unwrap().is_empty());
        assert_eq!(world.alerts.lock().unwrap().len(), 1);
        assert_eq!(*world.sweeps.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn customers_that_the_database_refuses_are_told_and_do_not_stop_the_shared_files() {
        let (world, originals) =
            of(&["refused", "whole", "refused", "refused", "refused", "whole"]);
        originals.handle(clock::now()).await.unwrap();
        let left: Vec<_> = world.due.lock().unwrap().iter().map(|of| of.1).collect();
        assert_eq!(left, ["refused", "refused", "refused", "refused", "whole"]);
        assert_eq!(*world.reads.lock().unwrap(), 5);
        assert_eq!(world.alerts.lock().unwrap().len(), 1);
        assert_eq!(*world.sweeps.lock().unwrap(), 1);
    }

    /// Also of what the properties found before the run ended.
    #[tokio::test]
    async fn an_error_that_ends_the_run_is_told_before_it_goes_up() {
        for step in ["due", "shared files", "contests"] {
            let (world, originals) = with_properties(&[], &["gone"]);
            *world.refused.lock().unwrap() = step;
            let now = clock::now();
            for alerts in 1..=2 {
                let ended = originals.handle(now).await.unwrap_err();
                assert!(ended.to_string().contains(step), "{step}: {ended}");
                assert_eq!(world.alerts.lock().unwrap().len(), alerts, "{step}");
            }
            assert_eq!(*world.reads.lock().unwrap(), 1, "{step}: once a day");
        }
    }

    #[tokio::test]
    async fn the_files_of_a_deal_that_the_database_refuses_are_told() {
        for (step, alerts) in [("", 0), ("one of the shared files", 1)] {
            let (world, originals) = of(&[]);
            *world.refused.lock().unwrap() = step;
            world.shared.lock().unwrap().push(SharedFiles {
                workspace_id: Uuid::now_v7(),
                deal_id: Uuid::now_v7(),
            });
            originals.handle(clock::now()).await.unwrap();
            assert_eq!(world.alerts.lock().unwrap().len(), alerts, "{step}");
        }
    }

    #[tokio::test]
    async fn a_count_that_fails_does_not_stop_the_customers() {
        let (world, originals) = with_properties(&["whole"], &["whole"]);
        *world.cannot_count.lock().unwrap() = true;
        originals.handle(clock::now()).await.unwrap();
        assert!(world.properties.lock().unwrap().is_empty());
        assert!(world.due.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_storage_that_does_not_delete_is_asked_three_times_in_a_row_and_no_more() {
        let (world, originals) = with_properties(&[], &["whole"]);
        let keys = ["stuck", "stuck", "ok", "stuck", "stuck", "stuck", "ok"];
        *world.keys.lock().unwrap() = keys.map(String::from).to_vec();
        originals.handle(clock::now()).await.unwrap();
        assert!(world.properties.lock().unwrap().is_empty());
        assert_eq!(*world.deletes.lock().unwrap(), 6);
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
