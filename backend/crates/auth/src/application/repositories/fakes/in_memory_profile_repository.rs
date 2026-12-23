use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{
    PersonEvent, Profile, ProfileData, Registration, StepData, StoredFile,
};
use crate::enterprise::value_objects::ProfileFile;

#[derive(Default)]
pub struct InMemoryProfileRepository {
    profiles: Mutex<HashMap<Uuid, (Registration, ProfileData)>>,
    pub events: Mutex<Vec<PersonEvent>>,
    pub fails_to_write: bool,
}

impl InMemoryProfileRepository {
    pub fn with_user(user_id: Uuid, registration: Registration) -> Self {
        Self {
            profiles: Mutex::new(HashMap::from([(
                user_id,
                (registration, ProfileData::default()),
            )])),
            ..Self::default()
        }
    }

    fn update<T>(
        &self,
        user_id: Uuid,
        change: impl FnOnce(&mut ProfileData) -> Result<T, UseCaseError>,
    ) -> Result<T, UseCaseError> {
        if self.fails_to_write {
            return Err(UseCaseError::Internal("database is down".into()));
        }
        let mut profiles = self.profiles.lock().unwrap();
        change(&mut profiles.get_mut(&user_id).unwrap().1)
    }
}

#[async_trait]
impl ProfileRepository for InMemoryProfileRepository {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<Profile>, UseCaseError> {
        Ok(self
            .profiles
            .lock()
            .unwrap()
            .get(&user_id)
            .cloned()
            .map(|(registration, data)| Profile::restore(registration, data)))
    }

    async fn save_step(
        &self,
        user_id: Uuid,
        data: &StepData,
        expected_version: i32,
        event: Option<&PersonEvent>,
    ) -> Result<(), UseCaseError> {
        self.update(user_id, |profile| {
            let version = &mut profile.versions[data.step() as usize];
            if *version != expected_version {
                return Err(UseCaseError::Conflict("profile".into()));
            }
            *version += 1;
            match data.clone() {
                StepData::Identification(data) => profile.identification = data,
                StepData::Creci(data) => profile.creci = data,
                StepData::Contact(data) => profile.contact = data,
                StepData::ServiceArea(data) => profile.service_area = data,
                StepData::Presentation(data) => profile.presentation = data,
                StepData::BankDetails(data) => profile.bank_details = data,
            }
            Ok(())
        })?;
        self.events.lock().unwrap().extend(event.cloned());
        Ok(())
    }

    async fn replace_file(
        &self,
        user_id: Uuid,
        file: ProfileFile,
        stored: Option<StoredFile>,
        event: &PersonEvent,
    ) -> Result<Option<StoredFile>, UseCaseError> {
        let previous = self.update(user_id, |profile| {
            let current = match file {
                ProfileFile::Photo => &mut profile.photo,
                ProfileFile::CreciCard => &mut profile.creci_card,
            };
            Ok(std::mem::replace(current, stored))
        })?;
        self.events.lock().unwrap().push(event.clone());
        Ok(previous)
    }

    async fn record_reveal(&self, event: &PersonEvent) -> Result<(), UseCaseError> {
        if self.fails_to_write {
            return Err(UseCaseError::Internal("database is down".into()));
        }
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
