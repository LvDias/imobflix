use std::sync::{Arc, LazyLock};

use assistant::{AssistantConfig, AssistantContext};
use auth::AuthContext;
use axum::body::Bytes;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use customers::CustomersContext;
use finance::FinanceContext;
use properties::PhotoSpace;
use serde::Serialize;
use shared_kernel::{ErrorBody, UseCaseError};
use sqlx::PgPool;
use tracing::Instrument;
use utoipa::{OpenApi, ToSchema};

use crate::assistant_chat::{ApiTools, Chat, SignedInSessions};
use crate::assistant_members::AuthAssistantMembers;
use crate::assistant_records::AccountRecords;
use crate::bodies::{self, BodyLimits};
use crate::channel_routes;
use crate::dashboard_members::{self, AuthDashboardMembers};
use crate::dashboard_numbers::{NumbersOfScreens, ReadingsPerPerson};
use crate::deals::CustomersDealDirectory;
use crate::departure_route;
use crate::finance_members::AuthFinanceMembers;
use crate::personal_books::AssistantPersonalBooks;
use crate::property_members::properties_context;
use crate::rental_fees::PropertiesRentalFees;
use crate::terms_routes;
use crate::uploads::{self, UploadLimits};

#[derive(OpenApi)]
#[openapi(
    info(title = "Imobflix API"),
    paths(health, departure_route::start_departure),
    nest(
        (path = "/api", api = assistant::ApiDoc),
        (path = "/api", api = dashboards::ApiDoc),
        (path = "/api", api = audit::ApiDoc),
        (path = "/api", api = auth::ApiDoc),
        (path = "/api", api = billing::ApiDoc),
        (path = "/api", api = customers::ApiDoc),
        (path = "/api", api = finance::ApiDoc),
        (path = "/api", api = properties::ApiDoc)
    )
)]
pub struct ApiDoc;

pub fn router(
    pool: PgPool,
    auth: AuthContext,
    customers: CustomersContext,
    chat: Option<Chat>,
    photo_space: PhotoSpace,
    upload_limits: UploadLimits,
    body_limits: BodyLimits,
) -> Router {
    let api = closed_api(pool, &auth, customers, chat, photo_space, upload_limits);
    let departures_enabled = auth.departures_enabled();
    let router = Router::new()
        .nest(
            "/api",
            auth::protect(terms_routes::close(api, departures_enabled), &auth),
        )
        .fallback(async || UseCaseError::NotFound("route"))
        .method_not_allowed_fallback(async || UseCaseError::MethodNotAllowed);
    bodies::limit(router, body_limits)
        .layer(middleware::from_fn_with_state(
            auth,
            auth::resolve_client_ip,
        ))
        .layer(middleware::map_response(no_store))
        .layer(middleware::from_fn(name_the_route))
}

pub fn closed_api(
    pool: PgPool,
    auth: &AuthContext,
    customers: CustomersContext,
    chat: Option<Chat>,
    photo_space: PhotoSpace,
    upload_limits: UploadLimits,
) -> Router {
    let close = |api| channel_routes::close(api, channel_routes::OPEN);
    let config = chat.as_ref().map(|chat| chat.config.clone());
    let disk = photo_space.disk.clone();
    let api = routes(pool.clone(), auth, customers, config, photo_space);
    let api = close(uploads::limit(
        api,
        upload_limits,
        auth.rate_limiter(),
        disk,
    ));
    let asking = close(asking(pool, auth, chat, api.clone()));
    api.merge(asking)
}

/// `api` is what the tools read: already closed, and without the route that asks.
fn asking(pool: PgPool, auth: &AuthContext, chat: Option<Chat>, api: Router) -> Router {
    let Some(Chat {
        config,
        model,
        stopping,
        ..
    }) = chat
    else {
        return Router::new();
    };
    let finance = finance_context(&pool, auth);
    assistant::ask_router(
        &assistant_context(pool, auth, finance, Some(config)),
        Arc::new(SignedInSessions(auth.clone())),
        Arc::new(ApiTools {
            api: Router::new().nest("/api", api),
        }),
        model,
        stopping,
    )
}

#[cfg(test)]
pub fn routes_without_the_lock(
    pool: PgPool,
    auth: &AuthContext,
    customers: CustomersContext,
    chat: Option<Chat>,
    photo_space: PhotoSpace,
) -> Router {
    let config = chat.as_ref().map(|chat| chat.config.clone());
    let api = routes(pool.clone(), auth, customers, config, photo_space);
    api.clone().merge(asking(pool, auth, chat, api))
}

fn finance_context(pool: &PgPool, auth: &AuthContext) -> FinanceContext {
    FinanceContext::new(pool.clone(), Arc::new(AuthFinanceMembers(auth.clone())))
        .with_deals(Arc::new(CustomersDealDirectory::new(pool.clone())))
        .with_personal_in_chat(Arc::new(AssistantPersonalBooks {
            pool: pool.clone(),
            auth: auth.clone(),
        }))
}

fn assistant_context(
    pool: PgPool,
    auth: &AuthContext,
    finance: FinanceContext,
    config: Option<AssistantConfig>,
) -> AssistantContext {
    AssistantContext {
        pool: pool.clone(),
        config,
        members: Arc::new(AuthAssistantMembers(auth.clone())),
        records: Arc::new(AccountRecords { pool, finance }),
    }
}

fn routes(
    pool: PgPool,
    auth: &AuthContext,
    customers: CustomersContext,
    assistant: Option<AssistantConfig>,
    photo_space: PhotoSpace,
) -> Router {
    let properties_context = properties_context(pool.clone(), auth, &customers, photo_space);
    let departure = departure_route::router(pool.clone(), auth, customers.encryption.clone());
    let contract_templates = match auth.contract_templates_enabled() {
        true => customers::contract_templates_router(&customers),
        false => Router::new(),
    };
    let customers = customers::router(&customers);
    let finance = finance_context(&pool, auth);
    let assistant = assistant_context(pool.clone(), auth, finance.clone(), assistant);
    let properties = match auth.properties_enabled() {
        true => properties::router(&properties_context),
        false => Router::new(),
    };
    let developments = match auth.developments_enabled() {
        true => properties::developments_router(&properties_context),
        false => Router::new(),
    };
    let rental_months = match auth.rental_months_enabled() {
        true => properties::rental_months_router(&properties_context),
        false => Router::new(),
    };
    let rental_fees = match auth.rental_fees_enabled() {
        true => finance::rental_fees_router(&finance, Arc::new(PropertiesRentalFees(pool.clone()))),
        false => Router::new(),
    };
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(openapi))
        .with_state(pool.clone())
        .merge(assistant::router(assistant))
        .merge(audit::router(pool.clone()))
        .merge(auth::router(auth.clone().with_own_dashboards(Arc::new(
            AuthDashboardMembers(pool.clone()),
        ))))
        .merge(dashboards::router(dashboard_members::context(&pool)))
        .merge(dashboards::numbers_router(
            Arc::new(NumbersOfScreens::new(&pool, auth)),
            Arc::new(ReadingsPerPerson(auth.rate_limiter())),
        ))
        .merge(billing::router(pool))
        .merge(customers)
        .merge(contract_templates)
        .merge(departure)
        .merge(finance::router(finance))
        .merge(rental_fees)
        .merge(properties)
        .merge(developments)
        .merge(rental_months)
}

/// Each line that a request writes in the log says its route. Only the model of it: the address may have an
/// id, a search or the key of a form.
pub async fn name_the_route(request: Request, next: Next) -> Response {
    let route = request.extensions().get::<MatchedPath>().cloned();
    let route = route.as_ref().map_or("unknown", MatchedPath::as_str);
    // At the level of an error, so that no `RUST_LOG` takes it out of the lines that remain.
    let span = tracing::error_span!("request", method = %request.method(), route);
    next.run(request).instrument(span).await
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

/// Put together once: it is large, never changes while the API runs, and anyone may ask for it.
static CONTRACT: LazyLock<Result<Bytes, String>> = LazyLock::new(|| {
    let contract = ApiDoc::openapi().to_json();
    contract.map(Bytes::from).map_err(|error| error.to_string())
});

async fn openapi() -> Result<impl IntoResponse, UseCaseError> {
    let contract = CONTRACT.clone().map_err(UseCaseError::Internal)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], contract))
}
