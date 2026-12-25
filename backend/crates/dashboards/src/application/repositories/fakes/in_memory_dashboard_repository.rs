use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::{Dashboard, Owner};

#[derive(Default)]
pub struct InMemoryDashboardRepository(pub Mutex<Vec<Dashboard>>);

#[async_trait]
impl DashboardRepository for InMemoryDashboardRepository {
    async fn list(&self, owner: Owner) -> Result<Vec<Dashboard>, UseCaseError> {
        let stored = self.0.lock().unwrap();
        let of_owner = stored.iter().filter(|one| one.owner == owner);
        Ok(of_owner.cloned().collect())
    }

    async fn find(&self, owner: Owner, id: Uuid) -> Result<Option<Dashboard>, UseCaseError> {
        let mut stored = self.list(owner).await?.into_iter();
        Ok(stored.find(|one| one.id == id))
    }

    async fn insert(&self, dashboard: &Dashboard, limit: usize) -> Result<bool, UseCaseError> {
        if self.list(dashboard.owner).await?.len() >= limit {
            return Ok(false);
        }
        self.0.lock().unwrap().push(dashboard.clone());
        Ok(true)
    }

    async fn update(&self, dashboard: &Dashboard) -> Result<bool, UseCaseError> {
        let mut stored = self.0.lock().unwrap();
        let before = stored.iter_mut().find(|one| {
            (one.owner, one.id, one.version + 1)
                == (dashboard.owner, dashboard.id, dashboard.version)
        });
        let Some(before) = before else {
            return Ok(false);
        };
        *before = dashboard.clone();
        Ok(true)
    }

    async fn delete(&self, owner: Owner, id: Uuid) -> Result<bool, UseCaseError> {
        let mut stored = self.0.lock().unwrap();
        let before = stored.len();
        stored.retain(|one| (one.owner, one.id) != (owner, id));
        Ok(stored.len() < before)
    }

    async fn members(&self) -> Result<Vec<Uuid>, UseCaseError> {
        let stored = self.0.lock().unwrap();
        Ok(stored.iter().map(|one| one.owner.member_id).collect())
    }

    async fn delete_of(&self, member_ids: &[Uuid]) -> Result<u64, UseCaseError> {
        let mut stored = self.0.lock().unwrap();
        let before = stored.len();
        stored.retain(|one| !member_ids.contains(&one.owner.member_id));
        Ok((before - stored.len()) as u64)
    }
}
