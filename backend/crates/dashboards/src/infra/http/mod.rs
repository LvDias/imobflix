mod numbers;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::usecases::dashboard::get::{GetDashboardRequest, GetDashboardUseCase};
use crate::application::usecases::dashboard::list::ListDashboardsUseCase;
use crate::application::usecases::dashboard::register::{
    RegisterDashboardRequest, RegisterDashboardUseCase,
};
use crate::application::usecases::dashboard::remove::{
    RemoveDashboardRequest, RemoveDashboardUseCase,
};
use crate::application::usecases::dashboard::update::{
    UpdateDashboardRequest, UpdateDashboardUseCase,
};
use crate::context::DashboardsContext;
use crate::enterprise::entities::{CardData, Dashboard};
use crate::infra::card::DashboardCardDto;
use crate::infra::database::PostgresDashboardRepository;

const MAX_BODY_BYTES: usize = 128 * 1024;

#[derive(OpenApi)]
#[openapi(paths(
    numbers::read_dashboard_numbers,
    list_dashboards,
    register_dashboard,
    get_dashboard,
    update_dashboard,
    remove_dashboard
))]
pub struct ApiDoc;

pub use numbers::numbers_router;

#[derive(Clone)]
struct DashboardState {
    list: Arc<ListDashboardsUseCase>,
    register: Arc<RegisterDashboardUseCase>,
    get: Arc<GetDashboardUseCase>,
    update: Arc<UpdateDashboardUseCase>,
    remove: Arc<RemoveDashboardUseCase>,
}

pub fn router(context: DashboardsContext) -> Router {
    let DashboardsContext { pool, members } = context;
    let dashboards = Arc::new(PostgresDashboardRepository::new(pool));
    let state = DashboardState {
        list: Arc::new(ListDashboardsUseCase::new(
            members.clone(),
            dashboards.clone(),
        )),
        register: Arc::new(RegisterDashboardUseCase::new(
            members.clone(),
            dashboards.clone(),
        )),
        get: Arc::new(GetDashboardUseCase::new(
            members.clone(),
            dashboards.clone(),
        )),
        update: Arc::new(UpdateDashboardUseCase::new(
            members.clone(),
            dashboards.clone(),
        )),
        remove: Arc::new(RemoveDashboardUseCase::new(members, dashboards)),
    };
    Router::new()
        .route("/dashboards", get(list_dashboards).post(register_dashboard))
        .route(
            "/dashboards/{id}",
            get(get_dashboard)
                .put(update_dashboard)
                .delete(remove_dashboard),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct RegisterDashboardBody {
    #[schema(max_length = 60)]
    name: String,
    /// In the order in which they fill the grid, on every screen.
    cards: Vec<DashboardCardDto>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct UpdateDashboardBody {
    /// The one that the page read.
    version: i32,
    #[schema(max_length = 60)]
    name: String,
    /// All of them: one that is not here is removed.
    cards: Vec<DashboardCardDto>,
}

#[derive(Serialize, ToSchema)]
struct DashboardDto {
    id: Uuid,
    name: String,
    cards: Vec<DashboardCardDto>,
    version: i32,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl From<Dashboard> for DashboardDto {
    fn from(dashboard: Dashboard) -> Self {
        Self {
            id: dashboard.id,
            cards: dashboard.cards.iter().map(Into::into).collect(),
            name: dashboard.name,
            version: dashboard.version,
            created_at: dashboard.created_at,
            updated_at: dashboard.updated_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct DashboardResponse {
    data: DashboardDto,
}

#[derive(Serialize, ToSchema)]
struct DashboardsResponse {
    data: Vec<DashboardDto>,
}

fn answer(dashboard: Dashboard) -> Json<DashboardResponse> {
    Json(DashboardResponse {
        data: dashboard.into(),
    })
}

fn found(path: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    path.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("dashboard"))
}

fn cards_of(cards: Vec<DashboardCardDto>) -> Result<Vec<CardData>, UseCaseError> {
    let data = |(place, card): (usize, DashboardCardDto)| {
        card.into_data().map_err(|error| match error {
            UseCaseError::Validation {
                field: Some(field),
                message,
            } => UseCaseError::validation(&format!("cards[{place}].{field}"), &message),
            error => error,
        })
    };
    cards.into_iter().enumerate().map(data).collect()
}

#[utoipa::path(
    get,
    path = "/dashboards",
    tag = "dashboards",
    operation_id = "listDashboards",
    responses(
        (status = 200, description = "The ones that this person arranged in this account, the oldest first, never paginated: up to 10. Only the arrangement, never a number. The ready-made one of the page is not stored", body = DashboardsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
    )
)]
async fn list_dashboards(
    State(state): State<DashboardState>,
    actor: Actor,
) -> Result<Json<DashboardsResponse>, UseCaseError> {
    let dashboards = state.list.handle(&actor).await?;
    Ok(Json(DashboardsResponse {
        data: dashboards.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/dashboards",
    tag = "dashboards",
    operation_id = "registerDashboard",
    request_body = RegisterDashboardBody,
    responses(
        (status = 201, description = "Created", body = DashboardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 409, description = "`dashboard_limit`: the person already has 10 in this account", body = ErrorBody),
        (status = 422, description = "Invalid field, as `cards[2].text`. A formula cites only cards of the same dashboard and never depends on itself. Up to 24 cards of numbers, which read up to 5 books, and 30 of formulas. A book, category or stage that the person does not open is stored, and its reading says so", body = ErrorBody),
    )
)]
async fn register_dashboard(
    State(state): State<DashboardState>,
    actor: Actor,
    body: Result<Json<RegisterDashboardBody>, JsonRejection>,
) -> Result<(StatusCode, Json<DashboardResponse>), UseCaseError> {
    let Json(body) = body?;
    let request = RegisterDashboardRequest {
        name: body.name,
        cards: cards_of(body.cards)?,
    };
    let dashboard = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, answer(dashboard)))
}

#[utoipa::path(
    get,
    path = "/dashboards/{id}",
    tag = "dashboards",
    operation_id = "getDashboard",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "A card that this version does not read comes as `unknown`, only with its place", body = DashboardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "It does not exist, or is of another person or account", body = ErrorBody),
    )
)]
async fn get_dashboard(
    State(state): State<DashboardState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DashboardResponse>, UseCaseError> {
    let request = GetDashboardRequest { id: found(id)? };
    Ok(answer(state.get.handle(&actor, request).await?))
}

#[utoipa::path(
    put,
    path = "/dashboards/{id}",
    tag = "dashboards",
    operation_id = "updateDashboard",
    params(("id" = Uuid, Path)),
    request_body = UpdateDashboardBody,
    responses(
        (status = 200, description = "Saved whole, with the next version", body = DashboardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "It does not exist, or is of another person or account", body = ErrorBody),
        (status = 409, description = "It changed since the page read it: nothing is saved", body = ErrorBody),
        (status = 422, description = "As when creating. An `unknown` card is refused: it has to be taken out first", body = ErrorBody),
    )
)]
async fn update_dashboard(
    State(state): State<DashboardState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateDashboardBody>, JsonRejection>,
) -> Result<Json<DashboardResponse>, UseCaseError> {
    let id = found(id)?;
    let Json(body) = body?;
    let request = UpdateDashboardRequest {
        id,
        version: body.version,
        name: body.name,
        cards: cards_of(body.cards)?,
    };
    Ok(answer(state.update.handle(&actor, request).await?))
}

#[utoipa::path(
    delete,
    path = "/dashboards/{id}",
    tag = "dashboards",
    operation_id = "removeDashboard",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased for good"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "It does not exist, or is of another person or account", body = ErrorBody),
    )
)]
async fn remove_dashboard(
    State(state): State<DashboardState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let request = RemoveDashboardRequest { id: found(id)? };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}
