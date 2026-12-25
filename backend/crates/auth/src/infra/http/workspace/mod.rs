use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Channel, ErrorBody, SignedInUser, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::usecases::workspace::register::{
    RegisterWorkspaceRequest, RegisterWorkspaceUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::value_objects::WorkspaceKind;
use crate::infra::database::PostgresWorkspaceRepository;

#[derive(OpenApi)]
#[openapi(paths(create_workspace))]
pub struct ApiDoc;

pub fn router(context: &AuthContext) -> Router {
    let register = Arc::new(RegisterWorkspaceUseCase {
        workspace_repository: Arc::new(PostgresWorkspaceRepository::new(context.pool.clone())),
        rate_limiter: context.rate_limiter.clone(),
        refused_documents: context.config.limits.refused_documents_per_user,
        limits: context.config.limits.accounts,
        agency_creation_enabled: context.config.agency_creation_enabled,
    });
    Router::new()
        .route("/workspaces", post(create_workspace))
        .with_state(register)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKindDto {
    Individual,
    Agency,
}

impl From<WorkspaceKind> for WorkspaceKindDto {
    fn from(kind: WorkspaceKind) -> Self {
        match kind {
            WorkspaceKind::Individual => WorkspaceKindDto::Individual,
            WorkspaceKind::Agency => WorkspaceKindDto::Agency,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum DocumentTypeDto {
    Cpf,
    Cnpj,
}

#[derive(Deserialize, ToSchema)]
struct CreateWorkspaceBody {
    #[schema(value_type = Option<WorkspaceKindDto>)]
    kind: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    #[schema(value_type = DocumentTypeDto)]
    document_type: String,
    #[serde(default)]
    document: String,
}

#[derive(Serialize, ToSchema)]
struct WorkspaceDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
struct WorkspaceResponse {
    data: WorkspaceDto,
}

#[utoipa::path(
    post,
    path = "/workspaces",
    tag = "workspace",
    operation_id = "createWorkspace",
    request_body = CreateWorkspaceBody,
    responses(
        (status = 201, description = "The workspace of the caller; repeating the same kind and document returns the one already created. Without kind, individual", body = WorkspaceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Agencies cannot be created yet (agency_unavailable), or the caller owns an account that is suspended (account_suspended)", body = ErrorBody),
        (status = 409, description = "conflict: the caller already owns an individual account. refused: the caller reached the number of agencies a person may own. Both whatever the document", body = ErrorBody),
        (status = 422, description = "Invalid kind, name, document_type or document, an agency without a CNPJ, or a document that cannot be used", body = ErrorBody),
        (status = 429, description = "Too many agencies created or too many refused documents today", body = ErrorBody),
    )
)]
async fn create_workspace(
    State(register): State<Arc<RegisterWorkspaceUseCase>>,
    user: SignedInUser,
    body: Result<Json<CreateWorkspaceBody>, JsonRejection>,
) -> Result<(StatusCode, Json<WorkspaceResponse>), UseCaseError> {
    let Json(body) = body?;
    let workspace = register
        .handle(
            user,
            RegisterWorkspaceRequest {
                kind: body.kind.unwrap_or_else(|| "individual".into()),
                name: body.name,
                document_type: body.document_type,
                document: body.document,
                channel: Channel::Web,
            },
        )
        .await?
        .data;
    Ok((
        StatusCode::CREATED,
        Json(WorkspaceResponse {
            data: WorkspaceDto {
                id: workspace.id(),
                name: workspace.name().to_string(),
            },
        }),
    ))
}
