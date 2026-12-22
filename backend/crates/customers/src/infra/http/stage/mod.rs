use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::usecases::stage::list::{ListStagesRequest, ListStagesUseCase};
use crate::context::CustomersContext;
use crate::enterprise::entities::Stage;
use crate::enterprise::value_objects::StageKind;
use crate::infra::database::PostgresStageRepository;

#[derive(OpenApi)]
#[openapi(paths(list_stages))]
pub struct ApiDoc;

#[derive(Clone)]
struct StageState {
    list: Arc<ListStagesUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let stages = Arc::new(PostgresStageRepository::new(context.pool.clone()));
    let state = StageState {
        list: Arc::new(ListStagesUseCase::new(stages)),
    };
    Router::new()
        .route("/stages", get(list_stages))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum StageKindDto {
    New,
    Open,
    Documentation,
    Closed,
    Lost,
}

impl From<StageKind> for StageKindDto {
    fn from(kind: StageKind) -> Self {
        match kind {
            StageKind::New => Self::New,
            StageKind::Open => Self::Open,
            StageKind::Documentation => Self::Documentation,
            StageKind::Closed => Self::Closed,
            StageKind::Lost => Self::Lost,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct StageDto {
    id: Uuid,
    name: String,
    kind: StageKindDto,
}

impl From<Stage> for StageDto {
    fn from(stage: Stage) -> Self {
        Self {
            id: stage.id(),
            name: stage.name().to_string(),
            kind: stage.kind().into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct StageListResponse {
    data: Vec<StageDto>,
}

#[utoipa::path(
    get,
    path = "/stages",
    tag = "stage",
    operation_id = "listStages",
    responses(
        (status = 200, description = "Every stage of the funnel, in order; never paginated, because a workspace has at most 20", body = StageListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
    )
)]
async fn list_stages(
    State(state): State<StageState>,
    actor: Actor,
) -> Result<Json<StageListResponse>, UseCaseError> {
    let response = state.list.handle(&actor, ListStagesRequest).await?;
    Ok(Json(StageListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}
