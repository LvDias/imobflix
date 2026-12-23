use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::usecases::checklist::list::{
    ListChecklistItemsRequest, ListChecklistItemsUseCase,
};
use crate::application::usecases::checklist::register::{
    RegisterChecklistItemRequest, RegisterChecklistItemUseCase,
};
use crate::application::usecases::checklist::remove::{
    RemoveChecklistItemRequest, RemoveChecklistItemUseCase,
};
use crate::application::usecases::checklist::update::{
    UpdateChecklistItemRequest, UpdateChecklistItemUseCase,
};
use crate::context::CustomersContext;
use crate::enterprise::entities::ChecklistItem;
use crate::infra::database::PostgresChecklistRepository;
use crate::infra::http::options::present;

#[derive(OpenApi)]
#[openapi(paths(
    list_checklist_items,
    register_checklist_item,
    update_checklist_item,
    remove_checklist_item
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ChecklistState {
    list: Arc<ListChecklistItemsUseCase>,
    register: Arc<RegisterChecklistItemUseCase>,
    remove: Arc<RemoveChecklistItemUseCase>,
    update: Arc<UpdateChecklistItemUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let items = Arc::new(PostgresChecklistRepository::new(context.pool.clone()));
    let state = ChecklistState {
        list: Arc::new(ListChecklistItemsUseCase::new(items.clone())),
        register: Arc::new(RegisterChecklistItemUseCase::new(items.clone())),
        remove: Arc::new(RemoveChecklistItemUseCase::new(items.clone())),
        update: Arc::new(UpdateChecklistItemUseCase::new(items)),
    };
    Router::new()
        .route(
            "/deals/{id}/checklist",
            get(list_checklist_items).post(register_checklist_item),
        )
        .route(
            "/deals/{id}/checklist/{item_id}",
            patch(update_checklist_item).delete(remove_checklist_item),
        )
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct ChecklistItemDto {
    id: Uuid,
    version: i64,
    text: String,
    done: bool,
}

impl From<ChecklistItem> for ChecklistItemDto {
    fn from(item: ChecklistItem) -> Self {
        Self {
            id: item.id(),
            version: item.version(),
            text: item.text().to_string(),
            done: item.done(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ChecklistItemResponse {
    data: ChecklistItemDto,
}

impl From<ChecklistItem> for ChecklistItemResponse {
    fn from(item: ChecklistItem) -> Self {
        Self { data: item.into() }
    }
}

#[derive(Serialize, ToSchema)]
struct ChecklistResponse {
    data: Vec<ChecklistItemDto>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "position starts at 1; without it, or past the end, the item goes last. To undo a removal, send the text, done and position it had"
)]
struct RegisterChecklistItemBody {
    #[serde(default)]
    #[schema(required = true, min_length = 1, max_length = 200)]
    text: String,
    #[serde(default)]
    done: bool,
    #[schema(minimum = 1)]
    position: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "An omitted field stays. position starts at 1 and does not move the version; text and done do"
)]
struct UpdateChecklistItemBody {
    version: i64,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = String, required = false, min_length = 1, max_length = 200)]
    text: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = bool, required = false)]
    done: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = u32, required = false, minimum = 1)]
    position: Option<u32>,
}

fn deal_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("deal"))
}

fn item_id(ids: Result<Path<(Uuid, Uuid)>, PathRejection>) -> Result<(Uuid, Uuid), UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("checklist item"))
}

#[utoipa::path(
    get,
    path = "/deals/{id}/checklist",
    tag = "checklist",
    operation_id = "listChecklistItems",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every item, in order; never paginated, because a deal has at most 50", body = ChecklistResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal not found in this workspace", body = ErrorBody),
    )
)]
async fn list_checklist_items(
    State(state): State<ChecklistState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ChecklistResponse>, UseCaseError> {
    let deal_id = deal_id(id)?;
    let request = ListChecklistItemsRequest { deal_id };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(ChecklistResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/deals/{id}/checklist",
    tag = "checklist",
    operation_id = "registerChecklistItem",
    params(("id" = Uuid, Path)),
    request_body = RegisterChecklistItemBody,
    responses(
        (status = 201, description = "Added", body = ChecklistItemResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal not found in this workspace", body = ErrorBody),
        (status = 409, description = "refused: everybody in the deal was anonymized", body = ErrorBody),
        (status = 422, description = "Invalid field, or 50 items already (field text)", body = ErrorBody),
    )
)]
async fn register_checklist_item(
    State(state): State<ChecklistState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterChecklistItemBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ChecklistItemResponse>), UseCaseError> {
    let deal_id = deal_id(id)?;
    let Json(body) = body?;
    let request = RegisterChecklistItemRequest {
        deal_id,
        text: body.text,
        done: body.done,
        position: body.position,
    };
    let response = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    patch,
    path = "/deals/{id}/checklist/{item_id}",
    tag = "checklist",
    operation_id = "updateChecklistItem",
    params(("id" = Uuid, Path), ("item_id" = Uuid, Path)),
    request_body = UpdateChecklistItemBody,
    responses(
        (status = 200, description = "Saved", body = ChecklistItemResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal or item not found in this workspace", body = ErrorBody),
        (status = 409, description = "Someone else changed the item first", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_checklist_item(
    State(state): State<ChecklistState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateChecklistItemBody>, JsonRejection>,
) -> Result<Json<ChecklistItemResponse>, UseCaseError> {
    let (deal_id, id) = item_id(ids)?;
    let Json(body) = body?;
    let request = UpdateChecklistItemRequest {
        deal_id,
        id,
        version: body.version,
        text: body.text,
        done: body.done,
        position: body.position,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/deals/{id}/checklist/{item_id}",
    tag = "checklist",
    operation_id = "removeChecklistItem",
    params(("id" = Uuid, Path), ("item_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed", body = ChecklistItemResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal or item not found in this workspace", body = ErrorBody),
    )
)]
async fn remove_checklist_item(
    State(state): State<ChecklistState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<ChecklistItemResponse>, UseCaseError> {
    let (deal_id, id) = item_id(ids)?;
    let request = RemoveChecklistItemRequest { deal_id, id };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
