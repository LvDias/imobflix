use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Plan, Subscription};

#[async_trait]
pub trait SubscriptionRepository: Send + Sync {
    async fn insert(
        &self,
        subscription: &Subscription,
        audit: &OutboxEvent,
    ) -> Result<Subscription, UseCaseError>;

    async fn find_with_plan(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<(Subscription, Plan)>, UseCaseError>;
}
