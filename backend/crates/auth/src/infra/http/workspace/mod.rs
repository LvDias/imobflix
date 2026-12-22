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
use crate::infra::database::{PostgresMembershipRepository, PostgresWorkspaceRepository};

#[derive(OpenApi)]
#[openapi(paths(create_workspace))]
pub struct ApiDoc;

pub fn router(context: &AuthContext) -> Router {
    let register = Arc::new(RegisterWorkspaceUseCase::new(
        Arc::new(PostgresWorkspaceRepository::new(context.pool.clone())),
        Arc::new(PostgresMembershipRepository::new(context.pool.clone())),
        context.rate_limiter.clone(),
        context.config.limits.refused_documents_per_user,
    ));
    Router::new()
        .route("/workspaces", post(create_workspace))
        .with_state(register)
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
        (status = 201, description = "The workspace of the caller; repeating the request returns the one already created", body = WorkspaceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 409, description = "The caller is a member of someone else's workspace", body = ErrorBody),
        (status = 422, description = "Invalid name, document_type or document, or a document that cannot be used", body = ErrorBody),
        (status = 429, description = "Too many refused documents today", body = ErrorBody),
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
