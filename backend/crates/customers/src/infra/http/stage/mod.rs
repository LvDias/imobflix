use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::usecases::stage::list::{ListStagesRequest, ListStagesUseCase};
use crate::application::usecases::stage::register::{RegisterStageRequest, RegisterStageUseCase};
use crate::application::usecases::stage::remove::{RemoveStageRequest, RemoveStageUseCase};
use crate::application::usecases::stage::reorder::{ReorderStagesRequest, ReorderStagesUseCase};
use crate::application::usecases::stage::update::{UpdateStageRequest, UpdateStageUseCase};
use crate::context::CustomersContext;
use crate::enterprise::entities::Stage;
use crate::enterprise::value_objects::FunnelKind;
use crate::infra::database::PostgresStageRepository;
use crate::infra::http::options::{FunnelKindDto, SimpleStageDto, StageKindDto};

#[derive(OpenApi)]
#[openapi(paths(list_stages, create_stage, update_stage, reorder_stages, remove_stage))]
pub struct ApiDoc;

#[derive(Clone)]
struct StageState {
    list: Arc<ListStagesUseCase>,
    register: Arc<RegisterStageUseCase>,
    update: Arc<UpdateStageUseCase>,
    reorder: Arc<ReorderStagesUseCase>,
    remove: Arc<RemoveStageUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let stages = Arc::new(PostgresStageRepository::new(
        context.pool.clone(),
        context.rent_funnel_enabled,
    ));
    let state = StageState {
        list: Arc::new(ListStagesUseCase::new(stages.clone())),
        register: Arc::new(RegisterStageUseCase::new(stages.clone())),
        update: Arc::new(UpdateStageUseCase::new(stages.clone())),
        reorder: Arc::new(ReorderStagesUseCase::new(stages.clone())),
        remove: Arc::new(RemoveStageUseCase::new(stages)),
    };
    Router::new()
        .route("/stages", get(list_stages).post(create_stage))
        .route("/stages/order", put(reorder_stages))
        .route("/stages/{id}", patch(update_stage).delete(remove_stage))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
pub struct StageDto {
    id: Uuid,
    name: String,
    kind: StageKindDto,
    /// Only when it is of the rental funnel.
    #[serde(skip_serializing_if = "Option::is_none")]
    funnel: Option<FunnelKindDto>,
    /// What the captor of a linked property reads, instead of the name. Only in an agency, and only in
    /// /stages: the board leaves it out.
    #[serde(skip_serializing_if = "Option::is_none")]
    simple_stage: Option<SimpleStageDto>,
}

/// Sales are the rule, and go unsaid.
pub fn rental(funnel: FunnelKind) -> Option<FunnelKindDto> {
    (funnel == FunnelKind::Rent).then(|| funnel.into())
}

impl StageDto {
    fn of(actor: &Actor, stage: Stage) -> Self {
        let simple = actor.agency_member_id().map(|_| stage.simple().into());
        Self {
            simple_stage: simple,
            ..stage.into()
        }
    }
}

impl From<Stage> for StageDto {
    fn from(stage: Stage) -> Self {
        Self {
            id: stage.id(),
            name: stage.name().to_string(),
            kind: stage.kind().into(),
            funnel: rental(stage.funnel()),
            simple_stage: None,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct StageResponse {
    data: StageDto,
}

impl StageResponse {
    fn of(actor: &Actor, stage: Stage) -> Self {
        Self {
            data: StageDto::of(actor, stage),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct StageListResponse {
    data: Vec<StageDto>,
}

impl StageListResponse {
    fn of(actor: &Actor, stages: Vec<Stage>) -> Self {
        let stages = stages.into_iter().map(|stage| StageDto::of(actor, stage));
        Self {
            data: stages.collect(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
struct StageBody {
    #[serde(default)]
    name: String,
    /// Without it, or null, sale. rent is refused while the account has no rental funnel.
    #[serde(default)]
    funnel: Option<FunnelKindDto>,
}

#[derive(Deserialize, ToSchema)]
struct UpdateStageBody {
    /// Without it, or null, it stays as it is, and then simple_stage has to come.
    #[serde(default)]
    name: Option<String>,
    /// Without it, or null, it stays as it is. Only in an agency: in_contact, visit, proposal or
    /// documentation.
    #[serde(default)]
    simple_stage: Option<SimpleStageDto>,
}

#[derive(Deserialize, ToSchema)]
struct StageOrderBody {
    #[schema(max_items = 17)]
    stage_ids: Vec<Uuid>,
}

#[utoipa::path(
    get,
    path = "/stages",
    tag = "stage",
    operation_id = "listStages",
    responses(
        (status = 200, description = "Every stage of the funnel of sales, in order, and then the ones of the funnel of rentals, for an account that has it; never paginated, because a funnel has at most 20", body = StageListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
    )
)]
async fn list_stages(
    State(state): State<StageState>,
    actor: Actor,
) -> Result<Json<StageListResponse>, UseCaseError> {
    let response = state.list.handle(&actor, ListStagesRequest).await?;
    Ok(Json(StageListResponse::of(&actor, response.data)))
}

#[utoipa::path(
    post,
    path = "/stages",
    tag = "stage",
    operation_id = "createStage",
    request_body = StageBody,
    responses(
        (status = 201, description = "The new stage, right before the closed one, with the simple_stage of the one before it", body = StageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 409, description = "Someone else changed the funnel meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid or repeated name, 20 stages in that funnel already, or a rental funnel that the account does not have", body = ErrorBody),
    )
)]
async fn create_stage(
    State(state): State<StageState>,
    actor: Actor,
    body: Result<Json<StageBody>, JsonRejection>,
) -> Result<(StatusCode, Json<StageResponse>), UseCaseError> {
    let Json(body) = body?;
    let request = RegisterStageRequest {
        funnel: body.funnel.map_or(FunnelKind::Sale, Into::into),
        name: body.name,
    };
    let response = state.register.handle(&actor, request).await?;
    Ok((
        StatusCode::CREATED,
        Json(StageResponse::of(&actor, response.data)),
    ))
}

#[utoipa::path(
    patch,
    path = "/stages/{id}",
    tag = "stage",
    operation_id = "updateStage",
    params(("id" = Uuid, Path)),
    request_body = UpdateStageBody,
    responses(
        (status = 200, description = "The changed stage; its kind never changes", body = StageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Someone else changed the funnel meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid or repeated name, neither name nor simple_stage, a fixed stage, or a simple_stage that is not of the list or is sent by an individual account", body = ErrorBody),
    )
)]
async fn update_stage(
    State(state): State<StageState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateStageBody>, JsonRejection>,
) -> Result<Json<StageResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("stage"))?;
    let Json(body) = body?;
    let request = UpdateStageRequest {
        id,
        name: body.name,
        simple: body.simple_stage.map(Into::into),
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(StageResponse::of(&actor, response.data)))
}

#[utoipa::path(
    put,
    path = "/stages/order",
    tag = "stage",
    operation_id = "reorderStages",
    request_body = StageOrderBody,
    responses(
        (status = 200, description = "Every stage of that funnel in the new order", body = StageListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 409, description = "The list is not the current one: it must have every stage of one funnel between the first and the closed one, each once", body = ErrorBody),
        (status = 422, description = "A fixed stage in the list", body = ErrorBody),
    )
)]
async fn reorder_stages(
    State(state): State<StageState>,
    actor: Actor,
    body: Result<Json<StageOrderBody>, JsonRejection>,
) -> Result<Json<StageListResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = ReorderStagesRequest {
        stage_ids: body.stage_ids,
    };
    let response = state.reorder.handle(&actor, request).await?;
    Ok(Json(StageListResponse::of(&actor, response.data)))
}

#[utoipa::path(
    delete,
    path = "/stages/{id}",
    tag = "stage",
    operation_id = "removeStage",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The removed stage", body = StageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "refused: the stage has deals, and the message says how many; conflict: someone else changed the funnel meanwhile", body = ErrorBody),
        (status = 422, description = "A fixed stage", body = ErrorBody),
    )
)]
async fn remove_stage(
    State(state): State<StageState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<StageResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("stage"))?;
    let response = state
        .remove
        .handle(&actor, RemoveStageRequest { id })
        .await?;
    Ok(Json(StageResponse::of(&actor, response.data)))
}
