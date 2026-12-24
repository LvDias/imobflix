use std::sync::Arc;

use auth::AuthContext;
use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::middleware;
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use customers::CustomersContext;
use finance::FinanceContext;
use properties::PropertiesContext;
use serde::Serialize;
use shared_kernel::{ErrorBody, UseCaseError};
use sqlx::PgPool;
use utoipa::{OpenApi, ToSchema};

use crate::channel_routes;
use crate::deals::CustomersDealDirectory;
use crate::finance_members::AuthFinanceMembers;
use crate::property_members::AuthPropertyMembers;

#[derive(OpenApi)]
#[openapi(
    info(title = "Imobflix API"),
    paths(health),
    nest(
        (path = "/api", api = audit::ApiDoc),
        (path = "/api", api = auth::ApiDoc),
        (path = "/api", api = billing::ApiDoc),
        (path = "/api", api = customers::ApiDoc),
        (path = "/api", api = finance::ApiDoc),
        (path = "/api", api = properties::ApiDoc)
    )
)]
pub struct ApiDoc;

pub fn router(pool: PgPool, auth: AuthContext, customers: CustomersContext) -> Router {
    let api = channel_routes::close(routes(pool, &auth, customers), channel_routes::OPEN);
    Router::new()
        .nest("/api", auth::protect(api, &auth))
        .fallback(async || UseCaseError::NotFound("route"))
        .method_not_allowed_fallback(async || UseCaseError::MethodNotAllowed)
        .layer(middleware::map_response(no_store))
}

pub fn routes(pool: PgPool, auth: &AuthContext, customers: CustomersContext) -> Router {
    let customers = customers::router(&customers).layer(middleware::from_fn_with_state(
        auth.clone(),
        auth::resolve_client_ip,
    ));
    let finance = FinanceContext::new(pool.clone(), Arc::new(AuthFinanceMembers(auth.clone())))
        .with_deals(Arc::new(CustomersDealDirectory::new(pool.clone())));
    let properties = match auth.properties_enabled() {
        true => properties::router(&PropertiesContext {
            pool: pool.clone(),
            members: Arc::new(AuthPropertyMembers(auth.clone())),
        }),
        false => Router::new(),
    };
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi))
        .with_state(pool.clone())
        .merge(audit::router(pool.clone()))
        .merge(auth::router(auth.clone()))
        .merge(billing::router(pool))
        .merge(customers)
        .merge(finance::router(finance))
        .merge(properties)
}

async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[derive(Serialize, ToSchema)]
pub struct HealthResponse {
    status: &'static str,
}

#[utoipa::path(
    get,
    path = "/api/health",
    tag = "system",
    operation_id = "health",
    responses((status = 200, description = "OK", body = HealthResponse), (status = 500, description = "Database unavailable", body = ErrorBody))
)]
async fn health(State(pool): State<PgPool>) -> Result<Json<HealthResponse>, UseCaseError> {
    sqlx::query("SELECT 1").execute(&pool).await?;
    Ok(Json(HealthResponse { status: "ok" }))
}

async fn openapi() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
