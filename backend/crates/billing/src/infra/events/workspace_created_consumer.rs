use std::sync::Arc;

use shared_kernel::{OutboxEvent, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::system_actor;
use crate::application::usecases::subscription::register::{
    RegisterSubscriptionRequest, RegisterSubscriptionUseCase,
};
use crate::infra::database::PostgresSubscriptionRepository;

pub const WORKSPACE_CREATED: &str = "workspace.created";

pub struct WorkspaceCreatedConsumer {
    register: RegisterSubscriptionUseCase,
}

impl WorkspaceCreatedConsumer {
    pub fn new(pool: PgPool) -> Self {
        Self {
            register: RegisterSubscriptionUseCase::new(Arc::new(
                PostgresSubscriptionRepository::new(pool),
            )),
        }
    }

    pub async fn handle(&self, event: &OutboxEvent) -> Result<Uuid, UseCaseError> {
        let response = self
            .register
            .handle(
                &system_actor(event.workspace_id),
                RegisterSubscriptionRequest {
                    started_at: event.occurred_at,
                },
            )
            .await?;
        Ok(response.data.id())
    }
}
