use std::sync::Arc;

use shared_kernel::{OutboxEvent, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::system_actor;
use crate::application::usecases::usage_record::register::{
    RegisterUsageRecordRequest, RegisterUsageRecordUseCase,
};
use crate::enterprise::value_objects::UsageMetric;
use crate::infra::database::PostgresUsageRecordRepository;

pub struct UsageConsumer {
    register: RegisterUsageRecordUseCase,
}

impl UsageConsumer {
    pub fn new(pool: PgPool) -> Self {
        Self {
            register: RegisterUsageRecordUseCase::new(Arc::new(
                PostgresUsageRecordRepository::new(pool),
            )),
        }
    }

    pub async fn handle(
        &self,
        event: &OutboxEvent,
        metric: UsageMetric,
    ) -> Result<Uuid, UseCaseError> {
        let response = self
            .register
            .handle(
                &system_actor(event.workspace_id),
                RegisterUsageRecordRequest {
                    event_id: event.id,
                    metric,
                    occurred_at: event.occurred_at,
                },
            )
            .await?;
        Ok(response.data.id())
    }
}
