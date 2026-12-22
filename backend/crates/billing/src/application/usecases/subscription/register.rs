use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};
use time::OffsetDateTime;

use crate::application::repositories::traits::SubscriptionRepository;
use crate::application::usecases::REGISTER_PERMISSION;
use crate::enterprise::entities::{FREE_PLAN_ID, Subscription};

pub struct RegisterSubscriptionRequest {
    pub started_at: OffsetDateTime,
}

pub struct RegisterSubscriptionResponse {
    pub data: Subscription,
}

pub struct RegisterSubscriptionUseCase {
    subscription_repository: Arc<dyn SubscriptionRepository>,
}

impl RegisterSubscriptionUseCase {
    pub fn new(subscription_repository: Arc<dyn SubscriptionRepository>) -> Self {
        Self {
            subscription_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSubscriptionRequest,
    ) -> Result<RegisterSubscriptionResponse, UseCaseError> {
        actor.require(REGISTER_PERMISSION)?;

        let subscription =
            Subscription::new(actor.workspace_id(), FREE_PLAN_ID, request.started_at);
        let audit = AuditEntry::new(
            actor,
            AuditAction::Created,
            "subscription",
            subscription.id(),
            AuditChanges::new()
                .value("plan_id", subscription.plan_id().to_string())
                .value("status", subscription.status().as_str()),
        )
        .into_event(actor.workspace_id())?;

        let data = self
            .subscription_repository
            .insert(&subscription, &audit)
            .await?;

        Ok(RegisterSubscriptionResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{AUDIT_RECORDED, clock};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemorySubscriptionRepository;
    use crate::application::usecases::READ_PERMISSION;
    use crate::application::usecases::test_support::actor;

    #[tokio::test]
    async fn registers_one_audited_free_subscription_per_workspace() {
        let repository = Arc::new(InMemorySubscriptionRepository::default());
        let use_case = RegisterSubscriptionUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let system = actor(workspace_id, REGISTER_PERMISSION);
        let started_at = clock::now();

        let first = use_case
            .handle(&system, RegisterSubscriptionRequest { started_at })
            .await
            .unwrap();
        let second = use_case
            .handle(&system, RegisterSubscriptionRequest { started_at })
            .await
            .unwrap();

        assert_eq!(first.data.workspace_id(), workspace_id);
        assert_eq!(first.data.plan_id(), FREE_PLAN_ID);
        assert_eq!(first.data.started_at(), started_at);
        assert_eq!(second.data, first.data);
        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, AUDIT_RECORDED);
        assert_eq!(audits[0].workspace_id, workspace_id);
        assert_eq!(audits[0].payload["entity_id"], json!(first.data.id()));
    }

    #[tokio::test]
    async fn rejects_actor_without_permission_with_403() {
        let use_case =
            RegisterSubscriptionUseCase::new(Arc::new(InMemorySubscriptionRepository::default()));

        let error = use_case
            .handle(
                &actor(Uuid::now_v7(), READ_PERMISSION),
                RegisterSubscriptionRequest {
                    started_at: clock::now(),
                },
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
    }
}
