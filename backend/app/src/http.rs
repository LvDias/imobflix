use auth::AuthContext;
use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use sqlx::PgPool;
use utoipa::{OpenApi, ToSchema};

#[derive(OpenApi)]
#[openapi(
    info(title = "Imobflix API"),
    paths(health),
    nest(
        (path = "/api", api = audit::ApiDoc),
        (path = "/api", api = auth::ApiDoc),
        (path = "/api", api = billing::ApiDoc)
    )
)]
pub struct ApiDoc;

pub fn router(pool: PgPool, auth: AuthContext, dev_actor: Option<Actor>) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi))
        .with_state(pool.clone())
        .merge(audit::router(pool.clone()))
        .merge(auth::router(auth.clone()))
        .merge(billing::router(pool));
    let api = auth::protect(api, &auth)
        .layer(middleware::from_fn_with_state(dev_actor, inject_dev_actor));
    Router::new()
        .nest("/api", api)
        .fallback(async || UseCaseError::NotFound("route"))
        .method_not_allowed_fallback(async || UseCaseError::MethodNotAllowed)
}

async fn inject_dev_actor(
    State(dev_actor): State<Option<Actor>>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(actor) = dev_actor {
        request.extensions_mut().insert(actor);
    }
    next.run(request).await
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
