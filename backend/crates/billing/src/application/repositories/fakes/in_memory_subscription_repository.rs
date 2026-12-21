use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::SubscriptionRepository;
use crate::enterprise::entities::{Plan, Subscription};

#[derive(Default)]
pub struct InMemorySubscriptionRepository {
    stored: Mutex<Vec<(Subscription, OutboxEvent)>>,
}

impl InMemorySubscriptionRepository {
    pub fn audits(&self) -> Vec<OutboxEvent> {
        let stored = self.stored.lock().unwrap();
        stored.iter().map(|(_, audit)| audit.clone()).collect()
    }
}

#[async_trait]
impl SubscriptionRepository for InMemorySubscriptionRepository {
    async fn insert(
        &self,
        subscription: &Subscription,
        audit: &OutboxEvent,
    ) -> Result<Subscription, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if let Some((existing, _)) = stored
            .iter()
            .find(|(existing, _)| existing.workspace_id() == subscription.workspace_id())
        {
            return Ok(existing.clone());
        }
        stored.push((subscription.clone(), audit.clone()));
        Ok(subscription.clone())
    }

    async fn find_with_plan(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<(Subscription, Plan)>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        Ok(stored
            .iter()
            .find(|(subscription, _)| subscription.workspace_id() == workspace_id)
            .map(|(subscription, _)| {
                (
                    subscription.clone(),
                    Plan::restore("Gratuito".into(), None, None),
                )
            }))
    }
}
