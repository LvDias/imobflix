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

use crate::application::repositories::traits::{LabelTarget, LabelUsage};
use crate::application::usecases::label::assign::{AssignLabelsRequest, AssignLabelsUseCase};
use crate::application::usecases::label::list::{ListLabelsRequest, ListLabelsUseCase};
use crate::application::usecases::label::register::{RegisterLabelRequest, RegisterLabelUseCase};
use crate::application::usecases::label::remove::{RemoveLabelRequest, RemoveLabelUseCase};
use crate::application::usecases::label::update::{UpdateLabelRequest, UpdateLabelUseCase};
use crate::context::CustomersContext;
use crate::enterprise::entities::Label;
use crate::infra::database::PostgresLabelRepository;
use crate::infra::http::options::{LabelColorDto, present};

#[derive(OpenApi)]
#[openapi(paths(
    list_labels,
    register_label,
    update_label,
    remove_label,
    assign_contact_labels,
    assign_deal_labels
))]
pub struct ApiDoc;

#[derive(Clone)]
struct LabelState {
    assign: Arc<AssignLabelsUseCase>,
    list: Arc<ListLabelsUseCase>,
    register: Arc<RegisterLabelUseCase>,
    remove: Arc<RemoveLabelUseCase>,
    update: Arc<UpdateLabelUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let labels = Arc::new(PostgresLabelRepository::new(context.pool.clone()));
    let state = LabelState {
        assign: Arc::new(AssignLabelsUseCase::new(labels.clone())),
        list: Arc::new(ListLabelsUseCase::new(labels.clone())),
        register: Arc::new(RegisterLabelUseCase::new(labels.clone())),
        remove: Arc::new(RemoveLabelUseCase::new(labels.clone())),
        update: Arc::new(UpdateLabelUseCase::new(labels)),
    };
    Router::new()
        .route("/labels", get(list_labels).post(register_label))
        .route("/labels/{id}", patch(update_label).delete(remove_label))
        .route("/contacts/{id}/labels", patch(assign_contact_labels))
        .route("/deals/{id}/labels", patch(assign_deal_labels))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct LabelDto {
    id: Uuid,
    name: String,
    color: LabelColorDto,
}

impl From<Label> for LabelDto {
    fn from(label: Label) -> Self {
        Self {
            id: label.id(),
            name: label.name().to_string(),
            color: label.color().into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct LabelResponse {
    data: LabelDto,
}

impl From<Label> for LabelResponse {
    fn from(label: Label) -> Self {
        Self { data: label.into() }
    }
}

#[derive(Serialize, ToSchema)]
struct LabelUsageDto {
    id: Uuid,
    name: String,
    color: LabelColorDto,
    contacts: u64,
    deals: u64,
}

impl From<LabelUsage> for LabelUsageDto {
    fn from(usage: LabelUsage) -> Self {
        let label = LabelDto::from(usage.label);
        Self {
            id: label.id,
            name: label.name,
            color: label.color,
            contacts: usage.contacts,
            deals: usage.deals,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct LabelListResponse {
    data: Vec<LabelUsageDto>,
}

#[derive(Serialize, ToSchema)]
struct AssignedLabelsResponse {
    data: Vec<LabelDto>,
}

#[derive(Deserialize, ToSchema)]
struct RegisterLabelBody {
    #[serde(default)]
    #[schema(required = true, min_length = 1, max_length = 40)]
    name: String,
    color: LabelColorDto,
}

#[derive(Deserialize, ToSchema)]
struct UpdateLabelBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = String, required = false, min_length = 1, max_length = 40)]
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = LabelColorDto, required = false)]
    color: Option<LabelColorDto>,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "Ids of labels; the ones in neither list stay as they are")]
struct AssignLabelsBody {
    #[serde(default)]
    add: Vec<Uuid>,
    #[serde(default)]
    remove: Vec<Uuid>,
}

fn path_id(
    entity: &'static str,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound(entity))
}

#[utoipa::path(
    get,
    path = "/labels",
    tag = "label",
    operation_id = "listLabels",
    responses(
        (status = 200, description = "Every label by name, with how many contacts and deals use it; never paginated, because a workspace has at most 50", body = LabelListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
    )
)]
async fn list_labels(
    State(state): State<LabelState>,
    actor: Actor,
) -> Result<Json<LabelListResponse>, UseCaseError> {
    let response = state.list.handle(&actor, ListLabelsRequest).await?;
    Ok(Json(LabelListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/labels",
    tag = "label",
    operation_id = "registerLabel",
    request_body = RegisterLabelBody,
    responses(
        (status = 201, description = "Registered", body = LabelResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid or repeated name, unknown color, or 50 labels already", body = ErrorBody),
    )
)]
async fn register_label(
    State(state): State<LabelState>,
    actor: Actor,
    body: Result<Json<RegisterLabelBody>, JsonRejection>,
) -> Result<(StatusCode, Json<LabelResponse>), UseCaseError> {
    let Json(body) = body?;
    let request = RegisterLabelRequest {
        name: body.name,
        color: body.color.into(),
    };
    let response = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    patch,
    path = "/labels/{id}",
    tag = "label",
    operation_id = "updateLabel",
    params(("id" = Uuid, Path)),
    request_body = UpdateLabelBody,
    responses(
        (status = 200, description = "Saved; an omitted field stays", body = LabelResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Someone else changed it at the same moment", body = ErrorBody),
        (status = 422, description = "Invalid or repeated name, or unknown color", body = ErrorBody),
    )
)]
async fn update_label(
    State(state): State<LabelState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateLabelBody>, JsonRejection>,
) -> Result<Json<LabelResponse>, UseCaseError> {
    let id = path_id("label", id)?;
    let Json(body) = body?;
    let request = UpdateLabelRequest {
        id,
        name: body.name,
        color: body.color.map(Into::into),
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/labels/{id}",
    tag = "label",
    operation_id = "removeLabel",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed, also from every contact and deal", body = LabelResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn remove_label(
    State(state): State<LabelState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<LabelResponse>, UseCaseError> {
    let id = path_id("label", id)?;
    let request = RemoveLabelRequest { id };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    patch,
    path = "/contacts/{id}/labels",
    tag = "label",
    operation_id = "assignContactLabels",
    params(("id" = Uuid, Path)),
    request_body = AssignLabelsBody,
    responses(
        (status = 200, description = "Every label of the contact after the change; its version does not move", body = AssignedLabelsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Contact not found in this workspace", body = ErrorBody),
        (status = 422, description = "A label that does not exist in this workspace, or is in both lists", body = ErrorBody),
    )
)]
async fn assign_contact_labels(
    State(state): State<LabelState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AssignLabelsBody>, JsonRejection>,
) -> Result<Json<AssignedLabelsResponse>, UseCaseError> {
    let target = LabelTarget::Contact(path_id("contact", id)?);
    assign(&state, &actor, target, body).await
}

#[utoipa::path(
    patch,
    path = "/deals/{id}/labels",
    tag = "label",
    operation_id = "assignDealLabels",
    params(("id" = Uuid, Path)),
    request_body = AssignLabelsBody,
    responses(
        (status = 200, description = "Every label of the deal after the change; its version does not move. A closed deal accepts it too", body = AssignedLabelsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal not found in this workspace", body = ErrorBody),
        (status = 422, description = "A label that does not exist in this workspace, or is in both lists", body = ErrorBody),
    )
)]
async fn assign_deal_labels(
    State(state): State<LabelState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AssignLabelsBody>, JsonRejection>,
) -> Result<Json<AssignedLabelsResponse>, UseCaseError> {
    let target = LabelTarget::Deal(path_id("deal", id)?);
    assign(&state, &actor, target, body).await
}

async fn assign(
    state: &LabelState,
    actor: &Actor,
    target: LabelTarget,
    body: Result<Json<AssignLabelsBody>, JsonRejection>,
) -> Result<Json<AssignedLabelsResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = AssignLabelsRequest {
        target,
        add: body.add,
        remove: body.remove,
    };
    let response = state.assign.handle(actor, request).await?;
    Ok(Json(AssignedLabelsResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}
