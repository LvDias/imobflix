use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use sqlx::PgPool;
use utoipa::{OpenApi, ToSchema};

use crate::application::usecases::subscription::get::{
    GetSubscriptionRequest, GetSubscriptionUseCase, SubscriptionOverview,
};
use crate::enterprise::value_objects::SubscriptionStatus;
use crate::infra::database::{PostgresSubscriptionRepository, PostgresUsageRecordRepository};

#[derive(OpenApi)]
#[openapi(paths(get_subscription))]
pub struct ApiDoc;

pub fn router(pool: PgPool) -> Router {
    let get_use_case = Arc::new(GetSubscriptionUseCase::new(
        Arc::new(PostgresSubscriptionRepository::new(pool.clone())),
        Arc::new(PostgresUsageRecordRepository::new(pool)),
    ));
    Router::new()
        .route("/subscription", get(get_subscription))
        .with_state(get_use_case)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum SubscriptionStatusDto {
    Preparing,
    Active,
}

#[derive(Serialize, ToSchema)]
struct PlanDto {
    name: String,
    published_properties_limit: Option<i64>,
    received_leads_limit: Option<i64>,
}

#[derive(Serialize, ToSchema)]
struct UsageDto {
    #[schema(example = "2026-12")]
    period: String,
    published_properties: i64,
    received_leads: i64,
}

#[derive(Serialize, ToSchema)]
struct SubscriptionDto {
    status: SubscriptionStatusDto,
    plan: Option<PlanDto>,
    usage: UsageDto,
}

impl From<SubscriptionOverview> for SubscriptionDto {
    fn from(overview: SubscriptionOverview) -> Self {
        let (status, plan) = match overview.subscription {
            None => (SubscriptionStatusDto::Preparing, None),
            Some((subscription, plan)) => (
                match subscription.status() {
                    SubscriptionStatus::Active => SubscriptionStatusDto::Active,
                },
                Some(PlanDto {
                    name: plan.name().to_string(),
                    published_properties_limit: plan.published_properties_limit(),
                    received_leads_limit: plan.received_leads_limit(),
                }),
            ),
        };
        Self {
            status,
            plan,
            usage: UsageDto {
                period: overview.period.to_string(),
                published_properties: overview.usage.published_properties,
                received_leads: overview.usage.received_leads,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SubscriptionResponse {
    data: SubscriptionDto,
}

#[utoipa::path(
    get,
    path = "/subscription",
    tag = "billing",
    operation_id = "getSubscription",
    responses(
        (status = 200, description = "Plan and usage of the current month; status is preparing and plan is null until the subscription exists", body = SubscriptionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission", body = ErrorBody),
    )
)]
async fn get_subscription(
    State(get_use_case): State<Arc<GetSubscriptionUseCase>>,
    actor: Actor,
) -> Result<Json<SubscriptionResponse>, UseCaseError> {
    let response = get_use_case.handle(&actor, GetSubscriptionRequest).await?;
    Ok(Json(SubscriptionResponse {
        data: response.data.into(),
    }))
}
