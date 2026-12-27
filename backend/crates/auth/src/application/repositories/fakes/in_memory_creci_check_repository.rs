use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::creci_check_repository::{
    AskedFrom, CreciCheckRecord, CreciCheckRepository,
};
use crate::enterprise::entities::creci_check::{CreciCheck, CreciCheckEvent};

/// Of one person.
#[derive(Default)]
pub struct InMemoryCreciCheckRepository {
    pub check: Mutex<Option<CreciCheck>>,
    pub events: Mutex<Vec<CreciCheckEvent>>,
}

#[async_trait]
impl CreciCheckRepository for InMemoryCreciCheckRepository {
    async fn find(&self, user_id: Uuid) -> Result<Option<CreciCheckRecord>, UseCaseError> {
        let check = self.check.lock().unwrap().clone();
        let events = self.events.lock().unwrap().iter().rev().cloned().collect();
        Ok(check
            .filter(|check| check.user_id == user_id)
            .map(|check| CreciCheckRecord { check, events }))
    }

    async fn ask(
        &self,
        check: &CreciCheck,
        event: &CreciCheckEvent,
        _: AskedFrom,
    ) -> Result<(), UseCaseError> {
        *self.check.lock().unwrap() = Some(check.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
