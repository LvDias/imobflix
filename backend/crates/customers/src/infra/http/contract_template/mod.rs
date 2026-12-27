use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::ListedTemplate;
use crate::application::usecases::contract_template::get::{
    GetContractTemplateRequest, GetContractTemplateUseCase,
};
use crate::application::usecases::contract_template::list::{
    ListContractTemplatesRequest, ListContractTemplatesUseCase,
};
use crate::application::usecases::contract_template::register::{
    RegisterContractTemplateRequest, RegisterContractTemplateUseCase,
};
use crate::application::usecases::contract_template::remove::{
    RemoveContractTemplateRequest, RemoveContractTemplateUseCase,
};
use crate::application::usecases::contract_template::update::{
    UpdateContractTemplateRequest, UpdateContractTemplateUseCase,
};
use crate::context::CustomersContext;
use crate::enterprise::entities::ContractTemplate;
use crate::infra::database::PostgresContractTemplateRepository;
use crate::infra::http::options::TemplateKindDto;

#[derive(OpenApi)]
#[openapi(paths(
    list_contract_templates,
    register_contract_template,
    get_contract_template,
    update_contract_template,
    remove_contract_template
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ContractTemplateState {
    get: Arc<GetContractTemplateUseCase>,
    list: Arc<ListContractTemplatesUseCase>,
    register: Arc<RegisterContractTemplateUseCase>,
    remove: Arc<RemoveContractTemplateUseCase>,
    update: Arc<UpdateContractTemplateUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let templates = Arc::new(PostgresContractTemplateRepository::new(
        context.pool.clone(),
    ));
    let state = ContractTemplateState {
        get: Arc::new(GetContractTemplateUseCase::new(templates.clone())),
        list: Arc::new(ListContractTemplatesUseCase::new(templates.clone())),
        register: Arc::new(RegisterContractTemplateUseCase::new(templates.clone())),
        remove: Arc::new(RemoveContractTemplateUseCase::new(templates.clone())),
        update: Arc::new(UpdateContractTemplateUseCase::new(templates)),
    };
    Router::new()
        .route(
            "/contract-templates",
            get(list_contract_templates).post(register_contract_template),
        )
        .route(
            "/contract-templates/{id}",
            get(get_contract_template)
                .put(update_contract_template)
                .delete(remove_contract_template),
        )
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct ListedContractTemplateDto {
    id: Uuid,
    name: String,
    kind: TemplateKindDto,
}

impl From<ListedTemplate> for ListedContractTemplateDto {
    fn from(template: ListedTemplate) -> Self {
        Self {
            id: template.id,
            name: template.name,
            kind: template.kind.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ContractTemplateListResponse {
    data: Vec<ListedContractTemplateDto>,
}

#[derive(Serialize, ToSchema)]
struct ContractTemplateDto {
    id: Uuid,
    version: i64,
    name: String,
    kind: TemplateKindDto,
    text: String,
}

#[derive(Serialize, ToSchema)]
struct ContractTemplateResponse {
    data: ContractTemplateDto,
}

impl From<ContractTemplate> for ContractTemplateResponse {
    fn from(template: ContractTemplate) -> Self {
        Self {
            data: ContractTemplateDto {
                id: template.id(),
                version: template.version(),
                name: template.name().to_string(),
                kind: template.kind().into(),
                text: template.text().to_string(),
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
struct RegisterContractTemplateBody {
    #[schema(
        description = "One for each attempt to register: sent again with it, the same content is saved once"
    )]
    action_id: Uuid,
    #[serde(default)]
    #[schema(required = true, min_length = 1, max_length = 80)]
    name: String,
    kind: TemplateKindDto,
    #[serde(default)]
    #[schema(required = true, min_length = 1, max_length = 30000)]
    text: String,
}

#[derive(Deserialize, ToSchema)]
struct UpdateContractTemplateBody {
    #[schema(description = "The version that was read")]
    version: i64,
    #[serde(default)]
    #[schema(required = true, min_length = 1, max_length = 80)]
    name: String,
    kind: TemplateKindDto,
    #[serde(default)]
    #[schema(required = true, min_length = 1, max_length = 30000)]
    text: String,
}

fn path_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("contract_template"))
}

#[utoipa::path(
    get,
    path = "/contract-templates",
    tag = "contract_template",
    operation_id = "listContractTemplates",
    responses(
        (status = 200, description = "Every template by name, without the text; never paginated, because a workspace has at most 50", body = ContractTemplateListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The templates are turned off", body = ErrorBody),
    )
)]
async fn list_contract_templates(
    State(state): State<ContractTemplateState>,
    actor: Actor,
) -> Result<Json<ContractTemplateListResponse>, UseCaseError> {
    let response = state
        .list
        .handle(&actor, ListContractTemplatesRequest)
        .await?;
    Ok(Json(ContractTemplateListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/contract-templates",
    tag = "contract_template",
    operation_id = "registerContractTemplate",
    request_body = RegisterContractTemplateBody,
    responses(
        (status = 201, description = "Registered, now or by an earlier request with the same action_id", body = ContractTemplateResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The template of this action_id was removed, or the templates are turned off", body = ErrorBody),
        (status = 422, description = "Invalid name, kind or text, or 50 templates already", body = ErrorBody),
    )
)]
async fn register_contract_template(
    State(state): State<ContractTemplateState>,
    actor: Actor,
    body: Result<Json<RegisterContractTemplateBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ContractTemplateResponse>), UseCaseError> {
    let Json(body) = body?;
    let request = RegisterContractTemplateRequest {
        action_id: body.action_id,
        name: body.name,
        kind: body.kind.into(),
        text: body.text,
    };
    let response = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/contract-templates/{id}",
    tag = "contract_template",
    operation_id = "getContractTemplate",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The template with its text, as the person wrote it: the fields are filled by the screen", body = ContractTemplateResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the templates are turned off", body = ErrorBody),
    )
)]
async fn get_contract_template(
    State(state): State<ContractTemplateState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ContractTemplateResponse>, UseCaseError> {
    let request = GetContractTemplateRequest { id: path_id(id)? };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/contract-templates/{id}",
    tag = "contract_template",
    operation_id = "updateContractTemplate",
    params(("id" = Uuid, Path)),
    request_body = UpdateContractTemplateBody,
    responses(
        (status = 200, description = "Saved, now or by an earlier request with the same content", body = ContractTemplateResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the templates are turned off", body = ErrorBody),
        (status = 409, description = "Someone else changed it after this version", body = ErrorBody),
        (status = 422, description = "Invalid name, kind or text", body = ErrorBody),
    )
)]
async fn update_contract_template(
    State(state): State<ContractTemplateState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateContractTemplateBody>, JsonRejection>,
) -> Result<Json<ContractTemplateResponse>, UseCaseError> {
    let id = path_id(id)?;
    let Json(body) = body?;
    let request = UpdateContractTemplateRequest {
        id,
        version: body.version,
        name: body.name,
        kind: body.kind.into(),
        text: body.text,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/contract-templates/{id}",
    tag = "contract_template",
    operation_id = "removeContractTemplate",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed, and its name and text erased", body = ContractTemplateResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the templates are turned off", body = ErrorBody),
    )
)]
async fn remove_contract_template(
    State(state): State<ContractTemplateState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ContractTemplateResponse>, UseCaseError> {
    let request = RemoveContractTemplateRequest { id: path_id(id)? };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
