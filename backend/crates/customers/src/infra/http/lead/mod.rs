mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::routing::patch;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

pub use self::dto::LeadDto;
use self::dto::{LeadResponse, UpdateLeadBody};
use crate::application::usecases::lead::update::{UpdateLeadRequest, UpdateLeadUseCase};
use crate::context::CustomersContext;
use crate::infra::database::PostgresLeadRepository;

#[derive(OpenApi)]
#[openapi(paths(update_lead))]
pub struct ApiDoc;

pub fn router(context: &CustomersContext) -> Router {
    let leads = Arc::new(PostgresLeadRepository::new(context.pool.clone()));
    Router::new()
        .route("/leads/{id}", patch(update_lead))
        .with_state(Arc::new(UpdateLeadUseCase::new(leads)))
}

#[utoipa::path(
    patch,
    path = "/leads/{id}",
    tag = "lead",
    operation_id = "updateLead",
    params(("id" = Uuid, Path)),
    request_body = UpdateLeadBody,
    responses(
        (status = 200, description = "OK", body = LeadResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or its deal was removed", body = ErrorBody),
        (status = 409, description = "Changed by someone else meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field; the source site neither enters nor leaves by hand", body = ErrorBody),
    )
)]
async fn update_lead(
    State(update): State<Arc<UpdateLeadUseCase>>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateLeadBody>, JsonRejection>,
) -> Result<Json<LeadResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("lead"))?;
    let Json(body) = body?;
    let request = UpdateLeadRequest {
        id,
        version: body.version,
        changes: body.into(),
    };
    let response = update.handle(&actor, request).await?;
    Ok(Json(LeadResponse {
        data: response.data.into(),
    }))
}
