use std::sync::{Arc, LazyLock};

use assistant::{AssistantConfig, AssistantContext};
use auth::AuthContext;
use axum::body::Bytes;
use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use catalogue::CatalogueContext;
use customers::CustomersContext;
use finance::FinanceContext;
use properties::PhotoSpace;
use serde::Serialize;
use shared_kernel::{ErrorBody, UseCaseError};
use sites::{SiteAccounts, SitesContext};
use sqlx::PgPool;
use tracing::Instrument;
use utoipa::{OpenApi, ToSchema};

use crate::account_sheets::SheetsOfModules;
use crate::assistant_chat::{ApiTools, Chat, SignedInSessions};
use crate::assistant_members::AuthAssistantMembers;
use crate::assistant_records::AccountRecords;
use crate::bodies::{self, BodyLimits};
use crate::catalogue_own_data::CatalogueOwnRecords;
use crate::channel_routes;
use crate::dashboard_members::{self, AuthDashboardMembers};
use crate::dashboard_numbers::{NumbersOfScreens, ReadingsPerPerson};
use crate::deals::CustomersDealDirectory;
use crate::departure_route;
use crate::finance_members::AuthFinanceMembers;
use crate::personal_books::AssistantPersonalBooks;
use crate::property_members::properties_context;
use crate::rental_fees::PropertiesRentalFees;
use crate::site_limits::{self, SiteLimits};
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
        (path = "/api", api = catalogue::ApiDoc),
        (path = "/api", api = customers::ApiDoc),
        (path = "/api", api = finance::ApiDoc),
        (path = "/api", api = properties::ApiDoc),
        (path = "/api", api = sites::ApiDoc)
    )
)]
struct DocOfEverybody;

/// The whole contract, for the frontend. What the API answers has the area of our team only while it is on.
pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        DocOfEverybody::openapi().nest("/api", auth::TeamApiDoc::openapi())
    }
}

/// What only exists when the operation configured it.
#[derive(Default)]
pub struct Configured {
    pub chat: Option<Chat>,
    pub sites: Option<SitesContext>,
    pub catalogue: Option<CatalogueContext>,
}

impl From<Option<Chat>> for Configured {
    fn from(chat: Option<Chat>) -> Self {
        Self {
            chat,
            ..Self::default()
        }
    }
}

pub fn router(
    pool: PgPool,
    auth: AuthContext,
    customers: CustomersContext,
    configured: impl Into<Configured>,
    photo_space: PhotoSpace,
    upload_limits: UploadLimits,
    body_limits: BodyLimits,
) -> Router {
    let api = closed_api(
        pool,
        &auth,
        customers,
        configured,
        photo_space,
        upload_limits,
    );
    let departures_enabled = auth.departures_enabled();
    let close = |routes| terms_routes::close(routes, departures_enabled);
    // Beside `/api` and never part of `closed_api`, so that the tools of the chat do not have it. Off, nothing of
    // it exists.
    let team = match auth.creci_review_enabled() {
        true => {
            let area = close(auth::platform_router(&auth));
            Router::new().nest("/api/platform", auth::for_the_team(area, &auth))
        }
        false => Router::new(),
    };
    let router = Router::new()
        .nest("/api", auth::protect(close(api), &auth))
        .merge(team)
        .fallback(async || UseCaseError::NotFound("route"))
        .method_not_allowed_fallback(async || UseCaseError::MethodNotAllowed);
    bodies::limit(router, body_limits)
        .layer(middleware::from_fn_with_state(
            auth,
            auth::resolve_client_ip,
        ))
        .layer(middleware::from_fn(no_store))
        .layer(middleware::from_fn(name_the_route))
}

pub fn closed_api(
    pool: PgPool,
    auth: &AuthContext,
    customers: CustomersContext,
    configured: impl Into<Configured>,
    photo_space: PhotoSpace,
    upload_limits: UploadLimits,
) -> Router {
    let close = |api| channel_routes::close(api, channel_routes::OPEN);
    let Configured {
        chat,
        sites,
        catalogue,
    } = configured.into();
    let config = chat.as_ref().map(|chat| chat.config.clone());
    let disk = photo_space.disk.clone();
    let api = routes(
        pool.clone(),
        auth,
        customers,
        config,
        sites,
        catalogue,
        photo_space,
    );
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
        improver,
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
        improver,
        stopping,
    )
}

#[cfg(test)]
pub fn routes_without_the_lock(
    pool: PgPool,
    auth: &AuthContext,
    customers: CustomersContext,
    configured: impl Into<Configured>,
    photo_space: PhotoSpace,
) -> Router {
    let Configured {
        chat,
        sites,
        catalogue,
    } = configured.into();
    let config = chat.as_ref().map(|chat| chat.config.clone());
    let api = routes(
        pool.clone(),
        auth,
        customers,
        config,
        sites,
        catalogue,
        photo_space,
    );
    api.clone().merge(asking(pool, auth, chat, api))
}

fn finance_context(pool: &PgPool, auth: &AuthContext) -> FinanceContext {
    FinanceContext::new(pool.clone(), Arc::new(AuthFinanceMembers(auth.clone())))
        .with_deals(Arc::new(CustomersDealDirectory::new(pool.clone())))
        .with_personal_in_chat(Arc::new(AssistantPersonalBooks {
            pool: pool.clone(),
            auth: auth.clone(),
        }))
        .with_account_balances(auth.account_balances_enabled())
        .with_undo_import(auth.undo_import_enabled())
        .with_auto_charges(auth.auto_charges_enabled())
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
    sites: Option<SitesContext>,
    catalogue: Option<CatalogueContext>,
    photo_space: PhotoSpace,
) -> Router {
    let properties_context = properties_context(pool.clone(), auth, &customers, photo_space);
    let departure = departure_route::router(pool.clone(), auth, customers.encryption.clone());
    let account_sheets = SheetsOfModules {
        pool: pool.clone(),
        encryption: customers.encryption.clone(),
    };
    let contract_templates = match auth.contract_templates_enabled() {
        true => customers::contract_templates_router(&customers),
        false => Router::new(),
    };
    let open_proposals =
        customers::open_proposals_router(&customers, auth.proposals_on_home_enabled());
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
    let units = match auth.development_units_enabled() {
        true => properties::units_router(&properties_context),
        false => Router::new(),
    };
    let rental_months = match auth.rental_months_enabled() {
        true => properties::rental_months_router(&properties_context),
        false => Router::new(),
    };
    let ad_texts = match auth.ad_texts_enabled() {
        true => properties::ad_texts_router(&properties_context),
        false => Router::new(),
    };
    // Off, no route of it exists, and its answers are the ones of any unknown address. A site is made of the properties.
    let sites = sites.filter(|sites| sites.switches.is_enabled && auth.properties_enabled());
    let site_accounts = match sites.as_ref().map(|sites| &sites.switches.accounts) {
        None => Some(Vec::new()),
        Some(SiteAccounts::Only(accounts)) => Some(accounts.iter().copied().collect()),
        Some(SiteAccounts::Checked) => None,
    };
    let auth_with_sites = auth.clone().with_site_accounts(site_accounts);
    let sites = match sites {
        Some(sites) => site_limits::limit(sites::router(&sites), SiteLimits::default()),
        None => Router::new(),
    };
    // What was stored is of the person also while it is off.
    let own_records = catalogue.clone().map(CatalogueOwnRecords);
    let catalogue = catalogue.filter(|_| auth.properties_enabled());
    let catalogue = catalogue.filter(|catalogue| catalogue.switches.is_enabled);
    let accounts = catalogue.iter().flat_map(|on| on.switches.accounts.keys());
    let auth_of_routes = auth_with_sites
        .with_catalogue_accounts(accounts.copied().collect())
        .with_own_dashboards(Arc::new(AuthDashboardMembers(pool.clone())))
        .with_account_sheets(Arc::new(account_sheets));
    let auth_of_routes = match own_records {
        Some(records) => auth_of_routes.with_own_records(Arc::new(records)),
        None => auth_of_routes,
    };
    let catalogue = catalogue.as_ref().map(catalogue::router);
    let rental_fees = match auth.rental_fees_enabled() {
        true => finance::rental_fees_router(&finance, Arc::new(PropertiesRentalFees(pool.clone()))),
        false => Router::new(),
    };
    let contract = match auth.creci_review_enabled() {
        true => &CONTRACT_WITH_THE_TEAM,
        false => &CONTRACT,
    };
    Router::new()
        .route("/health", get(health))
        .route("/openapi.json", get(move || openapi(contract)))
        .with_state(pool.clone())
        .merge(assistant::router(assistant))
        .merge(audit::router(pool.clone()))
        .merge(auth::router(auth_of_routes))
        .merge(dashboards::router(dashboard_members::context(&pool)))
        .merge(dashboards::numbers_router(
            Arc::new(NumbersOfScreens::new(&pool, auth)),
            Arc::new(ReadingsPerPerson(auth.rate_limiter())),
        ))
        .merge(billing::router(pool))
        .merge(catalogue.unwrap_or_default())
        .merge(customers)
        .merge(contract_templates)
        .merge(open_proposals)
        .merge(departure)
        .merge(finance::router(finance))
        .merge(rental_fees)
        .merge(properties)
        .merge(developments)
        .merge(units)
        .merge(rental_months)
        .merge(ad_texts)
        .merge(sites)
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

/// Every answer but a photo of a public site that was found.
async fn no_store(request: Request, next: Next) -> Response {
    let is_site_photo = site_limits::is_photo(&request);
    let mut response = next.run(request).await;
    let kept = match is_site_photo && response.status() == StatusCode::OK {
        true => "public, max-age=3600",
        false => "no-store",
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(kept));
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
type Contract = LazyLock<Result<Bytes, String>>;
static CONTRACT: Contract = LazyLock::new(|| in_bytes(&DocOfEverybody::openapi()));
static CONTRACT_WITH_THE_TEAM: Contract = LazyLock::new(|| in_bytes(&ApiDoc::openapi()));

fn in_bytes(contract: &utoipa::openapi::OpenApi) -> Result<Bytes, String> {
    let contract = contract.to_json();
    contract.map(Bytes::from).map_err(|error| error.to_string())
}

async fn openapi(contract: &'static Contract) -> Result<impl IntoResponse, UseCaseError> {
    let contract = LazyLock::force(contract);
    let contract = contract.clone().map_err(UseCaseError::Internal)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], contract))
}
