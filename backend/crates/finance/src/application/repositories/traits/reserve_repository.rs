use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{ReserveGoal, ReserveMovements, ReserveWindow};

#[async_trait]
pub trait ReserveRepository: Send + Sync {
    async fn goal(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Option<ReserveGoal>, UseCaseError>;

    async fn movements(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        window: ReserveWindow,
    ) -> Result<ReserveMovements, UseCaseError>;

    async fn create_goal(
        &self,
        goal: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update_goal(
        &self,
        before: &ReserveGoal,
        after: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
