use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::SubscriptionRepository;
use crate::enterprise::entities::{Plan, Subscription};
use crate::enterprise::value_objects::SubscriptionStatus;

pub struct PostgresSubscriptionRepository {
    pool: PgPool,
}

impl PostgresSubscriptionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct SubscriptionRow {
    id: Uuid,
    workspace_id: Uuid,
    plan_id: Uuid,
    status: String,
    started_at: OffsetDateTime,
    plan_name: String,
    published_properties_limit: Option<i64>,
    received_leads_limit: Option<i64>,
}

impl TryFrom<SubscriptionRow> for (Subscription, Plan) {
    type Error = UseCaseError;

    fn try_from(row: SubscriptionRow) -> Result<Self, Self::Error> {
        Ok((
            Subscription::restore(
                row.id,
                row.workspace_id,
                row.plan_id,
                SubscriptionStatus::parse(&row.status)?,
                row.started_at,
            ),
            Plan::restore(
                row.plan_name,
                row.published_properties_limit,
                row.received_leads_limit,
            ),
        ))
    }
}

#[async_trait]
impl SubscriptionRepository for PostgresSubscriptionRepository {
    async fn insert(
        &self,
        subscription: &Subscription,
        audit: &OutboxEvent,
    ) -> Result<Subscription, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO billing.subscriptions (id, workspace_id, plan_id, status, started_at) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (workspace_id) DO NOTHING",
        )
        .bind(subscription.id())
        .bind(subscription.workspace_id())
        .bind(subscription.plan_id())
        .bind(subscription.status().as_str())
        .bind(subscription.started_at())
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inserted == 1 {
            outbox::publish(&mut tx, audit).await?;
        }
        tx.commit().await?;

        self.find_with_plan(subscription.workspace_id())
            .await?
            .map(|(stored, _)| stored)
            .ok_or(UseCaseError::NotFound("subscription"))
    }

    async fn find_with_plan(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<(Subscription, Plan)>, UseCaseError> {
        sqlx::query_as::<_, SubscriptionRow>(
            "SELECT s.id, s.workspace_id, s.plan_id, s.status, s.started_at, p.name AS plan_name, \
             p.published_properties_limit, p.received_leads_limit \
             FROM billing.subscriptions s JOIN billing.plans p ON p.id = s.plan_id \
             WHERE s.workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::clock;

    use super::*;
    use crate::application::usecases::REGISTER_PERMISSION;
    use crate::application::usecases::subscription::register::{
        RegisterSubscriptionRequest, RegisterSubscriptionUseCase,
    };
    use crate::application::usecases::test_support::actor;
    use crate::enterprise::entities::FREE_PLAN_ID;

    async fn migrated(pool: &PgPool) {
        shared_kernel::migrate(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    async fn register(pool: &PgPool, workspace_id: Uuid) -> Subscription {
        RegisterSubscriptionUseCase::new(Arc::new(PostgresSubscriptionRepository::new(
            pool.clone(),
        )))
        .handle(
            &actor(workspace_id, REGISTER_PERMISSION),
            RegisterSubscriptionRequest {
                started_at: clock::now(),
            },
        )
        .await
        .unwrap()
        .data
    }

    #[sqlx::test(migrations = false)]
    async fn seeded_free_plan_costs_nothing_and_has_no_limits(pool: PgPool) {
        migrated(&pool).await;

        let plans: Vec<serde_json::Value> =
            sqlx::query_scalar("SELECT to_jsonb(plans) FROM billing.plans")
                .fetch_all(&pool)
                .await
                .unwrap();

        assert_eq!(
            plans,
            vec![serde_json::json!({
                "id": FREE_PLAN_ID,
                "name": "Gratuito",
                "monthly_price_cents": 0,
                "published_properties_limit": null,
                "published_properties_unit_price_cents": 0,
                "received_leads_limit": null,
                "received_leads_unit_price_cents": 0,
            })]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn simultaneous_registrations_store_one_subscription_and_one_audit_event(pool: PgPool) {
        migrated(&pool).await;
        let workspace_id = Uuid::now_v7();

        let tasks: Vec<_> = (0..5)
            .map(|_| {
                let pool = pool.clone();
                tokio::spawn(async move { register(&pool, workspace_id).await })
            })
            .collect();
        let mut stored = Vec::new();
        for task in tasks {
            stored.push(task.await.unwrap());
        }

        assert!(stored.iter().all(|subscription| subscription == &stored[0]));
        let subscriptions: i64 = sqlx::query_scalar("SELECT count(*) FROM billing.subscriptions")
            .fetch_one(&pool)
            .await
            .unwrap();
        let audited: Vec<String> =
            sqlx::query_scalar("SELECT payload->>'entity_id' FROM kernel.outbox")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(subscriptions, 1);
        assert_eq!(audited, vec![stored[0].id().to_string()]);
    }

    #[sqlx::test(migrations = false)]
    async fn workspace_cannot_read_another_workspace_subscription(pool: PgPool) {
        migrated(&pool).await;
        let repository = PostgresSubscriptionRepository::new(pool.clone());
        let workspace_a = Uuid::now_v7();
        let workspace_b = Uuid::now_v7();
        let subscription_a = register(&pool, workspace_a).await;

        assert_eq!(repository.find_with_plan(workspace_b).await.unwrap(), None);

        let subscription_b = register(&pool, workspace_b).await;
        assert_ne!(subscription_a.id(), subscription_b.id());
        let (found_a, _) = repository
            .find_with_plan(workspace_a)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found_a, subscription_a);
    }
}
