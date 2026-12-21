use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};

use crate::application::repositories::traits::{
    SubscriptionRepository, UsageRecordRepository, UsageTotals,
};
use crate::application::usecases::READ_PERMISSION;
use crate::enterprise::entities::{Plan, Subscription};
use crate::enterprise::value_objects::UsagePeriod;

pub struct SubscriptionOverview {
    pub subscription: Option<(Subscription, Plan)>,
    pub period: UsagePeriod,
    pub usage: UsageTotals,
}

pub struct GetSubscriptionRequest;

pub struct GetSubscriptionResponse {
    pub data: SubscriptionOverview,
}

pub struct GetSubscriptionUseCase {
    subscription_repository: Arc<dyn SubscriptionRepository>,
    usage_record_repository: Arc<dyn UsageRecordRepository>,
}

impl GetSubscriptionUseCase {
    pub fn new(
        subscription_repository: Arc<dyn SubscriptionRepository>,
        usage_record_repository: Arc<dyn UsageRecordRepository>,
    ) -> Self {
        Self {
            subscription_repository,
            usage_record_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetSubscriptionRequest,
    ) -> Result<GetSubscriptionResponse, UseCaseError> {
        actor.require(READ_PERMISSION)?;

        let period = UsagePeriod::containing(clock::now());
        let subscription = self
            .subscription_repository
            .find_with_plan(actor.workspace_id())
            .await?;
        let usage = self
            .usage_record_repository
            .totals(actor.workspace_id(), period)
            .await?;

        Ok(GetSubscriptionResponse {
            data: SubscriptionOverview {
                subscription,
                period,
                usage,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemorySubscriptionRepository, InMemoryUsageRecordRepository,
    };
    use crate::application::usecases::REGISTER_PERMISSION;
    use crate::application::usecases::subscription::register::{
        RegisterSubscriptionRequest, RegisterSubscriptionUseCase,
    };
    use crate::application::usecases::test_support::actor;
    use crate::enterprise::entities::{UsageRecord, UsageRecordData};
    use crate::enterprise::value_objects::UsageMetric;

    #[tokio::test]
    async fn returns_the_plan_and_only_the_usage_of_the_current_month() {
        let subscriptions = Arc::new(InMemorySubscriptionRepository::default());
        let usage = Arc::new(InMemoryUsageRecordRepository::default());
        let workspace_id = Uuid::now_v7();
        RegisterSubscriptionUseCase::new(subscriptions.clone())
            .handle(
                &actor(workspace_id, REGISTER_PERMISSION),
                RegisterSubscriptionRequest {
                    started_at: clock::now(),
                },
            )
            .await
            .unwrap();
        for occurred_at in [clock::now(), clock::now() - Duration::days(32)] {
            usage
                .insert(&UsageRecord::new(UsageRecordData {
                    event_id: Uuid::now_v7(),
                    workspace_id,
                    metric: UsageMetric::ReceivedLeads,
                    occurred_at,
                }))
                .await
                .unwrap();
        }

        let response = GetSubscriptionUseCase::new(subscriptions, usage)
            .handle(
                &actor(workspace_id, READ_PERMISSION),
                GetSubscriptionRequest,
            )
            .await
            .unwrap();

        let (subscription, plan) = response.data.subscription.unwrap();
        assert_eq!(subscription.workspace_id(), workspace_id);
        assert_eq!(plan.name(), "Gratuito");
        assert_eq!(
            response.data.usage,
            UsageTotals {
                published_properties: 0,
                received_leads: 1
            }
        );
    }

    #[tokio::test]
    async fn returns_no_subscription_and_zero_usage_while_not_ready() {
        let use_case = GetSubscriptionUseCase::new(
            Arc::new(InMemorySubscriptionRepository::default()),
            Arc::new(InMemoryUsageRecordRepository::default()),
        );

        let response = use_case
            .handle(
                &actor(Uuid::now_v7(), READ_PERMISSION),
                GetSubscriptionRequest,
            )
            .await
            .unwrap();

        assert_eq!(response.data.subscription, None);
        assert_eq!(
            response.data.usage,
            UsageTotals {
                published_properties: 0,
                received_leads: 0
            }
        );
    }

    #[tokio::test]
    async fn rejects_actor_without_permission_with_403() {
        let use_case = GetSubscriptionUseCase::new(
            Arc::new(InMemorySubscriptionRepository::default()),
            Arc::new(InMemoryUsageRecordRepository::default()),
        );

        let error = use_case
            .handle(&actor(Uuid::now_v7(), "audit:read"), GetSubscriptionRequest)
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
    }
}
