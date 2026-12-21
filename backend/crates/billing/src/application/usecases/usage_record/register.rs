use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::UsageRecordRepository;
use crate::application::usecases::REGISTER_PERMISSION;
use crate::enterprise::entities::{UsageRecord, UsageRecordData};
use crate::enterprise::value_objects::UsageMetric;

pub struct RegisterUsageRecordRequest {
    pub event_id: Uuid,
    pub metric: UsageMetric,
    pub occurred_at: OffsetDateTime,
}

pub struct RegisterUsageRecordResponse {
    pub data: UsageRecord,
}

pub struct RegisterUsageRecordUseCase {
    usage_record_repository: Arc<dyn UsageRecordRepository>,
}

impl RegisterUsageRecordUseCase {
    pub fn new(usage_record_repository: Arc<dyn UsageRecordRepository>) -> Self {
        Self {
            usage_record_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterUsageRecordRequest,
    ) -> Result<RegisterUsageRecordResponse, UseCaseError> {
        actor.require(REGISTER_PERMISSION)?;

        let record = UsageRecord::new(UsageRecordData {
            event_id: request.event_id,
            workspace_id: actor.workspace_id(),
            metric: request.metric,
            occurred_at: request.occurred_at,
        });

        let data = self.usage_record_repository.insert(&record).await?;

        Ok(RegisterUsageRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::fakes::InMemoryUsageRecordRepository;
    use crate::application::usecases::READ_PERMISSION;
    use crate::application::usecases::test_support::actor;

    fn request(event_id: Uuid) -> RegisterUsageRecordRequest {
        RegisterUsageRecordRequest {
            event_id,
            metric: UsageMetric::PublishedProperties,
            occurred_at: clock::now(),
        }
    }

    #[tokio::test]
    async fn counts_once_per_source_event() {
        let repository = Arc::new(InMemoryUsageRecordRepository::default());
        let use_case = RegisterUsageRecordUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let system = actor(workspace_id, REGISTER_PERMISSION);
        let event_id = Uuid::now_v7();

        let first = use_case.handle(&system, request(event_id)).await.unwrap();
        let again = use_case.handle(&system, request(event_id)).await.unwrap();
        use_case
            .handle(&system, request(Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(again.data, first.data);
        let totals = repository
            .totals(workspace_id, first.data.period())
            .await
            .unwrap();
        assert_eq!(totals.published_properties, 2);
        assert_eq!(totals.received_leads, 0);
    }

    #[tokio::test]
    async fn rejects_actor_without_permission_with_403() {
        let use_case =
            RegisterUsageRecordUseCase::new(Arc::new(InMemoryUsageRecordRepository::default()));

        let error = use_case
            .handle(
                &actor(Uuid::now_v7(), READ_PERMISSION),
                request(Uuid::now_v7()),
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
    }
}
