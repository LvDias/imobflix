mod shown;

use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};

use super::options::CatalogueMissingItemDto;
use super::people::{CatalogueBrokerDto, CatalogueCreciBody};
use super::{desk, door};
use crate::application::usecases::desk::CatalogueDesk;
use crate::application::usecases::participation::{ParticipationUseCase, SaveParticipationRequest};
use crate::context::CatalogueContext;
use crate::infra::database::{PostgresBlockRepository, PostgresParticipantRepository};

#[derive(OpenApi)]
#[openapi(paths(
    get_catalogue_participation,
    save_catalogue_participation,
    search_catalogue_broker
))]
pub struct ApiDoc;

pub fn router(context: &CatalogueContext) -> Router {
    let participation = ParticipationUseCase {
        switches: Arc::new(context.switches.clone()),
        door: door(context),
        brokers: context.ports.brokers.clone(),
        blocks: Arc::new(PostgresBlockRepository::new(context.pool.clone())),
        participants: Arc::new(PostgresParticipantRepository::new(context.pool.clone())),
        desk: context.ports.desk.clone(),
    };
    let search = Router::new()
        .route("/catalogue/brokers/search", post(search_catalogue_broker))
        .with_state(desk::desk(context));
    Router::new()
        .route(
            "/catalogue/participation",
            get(get_catalogue_participation).put(save_catalogue_participation),
        )
        .with_state(participation)
        .merge(search)
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Also for an account of the list that does not take part now: what it lacks, and nothing of anybody. A blocked one reads only is_blocked"
)]
pub struct CatalogueParticipationDto {
    /// It takes part and accepted the rules of now: the other routes answer.
    is_open: bool,
    is_blocked: bool,
    missing: Vec<CatalogueMissingItemDto>,
    partner_whatsapp: Option<String>,
    /// The text to accept now.
    rules_version: i16,
    /// Null: it never accepted one.
    accepted_rules_version: Option<i16>,
    has_offers: bool,
    /// 0: it never came in.
    version: i64,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueParticipationResponse {
    data: CatalogueParticipationDto,
}

#[derive(Deserialize, ToSchema)]
pub struct SaveCatalogueParticipationBody {
    version: i64,
    #[schema(max_length = 30)]
    partner_whatsapp: String,
    /// The text that the person read. An old one is refused.
    accepted_rules_version: i16,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueBrokerResponse {
    data: CatalogueBrokerDto,
}

#[utoipa::path(
    get,
    path = "/catalogue/participation",
    tag = "catalogue",
    operation_id = "getCatalogueParticipation",
    responses(
        (status = 200, description = "Whether the account takes part, and what is missing", body = CatalogueParticipationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account is not in the list", body = ErrorBody),
    )
)]
async fn get_catalogue_participation(
    State(participation): State<ParticipationUseCase>,
    actor: Actor,
) -> Result<Json<CatalogueParticipationResponse>, UseCaseError> {
    Ok(Json(participation.get(&actor).await?.into()))
}

#[utoipa::path(
    put,
    path = "/catalogue/participation",
    tag = "catalogue",
    operation_id = "saveCatalogueParticipation",
    request_body = SaveCatalogueParticipationBody,
    responses(
        (status = 200, description = "Saved, with the rules accepted", body = CatalogueParticipationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid number, or rules that are not the ones of now", body = ErrorBody),
    )
)]
async fn save_catalogue_participation(
    State(participation): State<ParticipationUseCase>,
    actor: Actor,
    body: Result<Json<SaveCatalogueParticipationBody>, JsonRejection>,
) -> Result<Json<CatalogueParticipationResponse>, UseCaseError> {
    let saved = participation.save(&actor, || {
        let Json(body) = body?;
        Ok(SaveParticipationRequest {
            version: body.version,
            partner_whatsapp: body.partner_whatsapp,
            accepted_rules_version: body.accepted_rules_version,
        })
    });
    Ok(Json(saved.await?.into()))
}

#[utoipa::path(
    post,
    path = "/catalogue/brokers/search",
    tag = "catalogue",
    operation_id = "searchCatalogueBroker",
    request_body = CatalogueCreciBody,
    responses(
        (status = 200, description = "The only broker with this CRECI", body = CatalogueBrokerResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or there is not one broker with this CRECI. It does not say why", body = ErrorBody),
        (status = 422, description = "Invalid CRECI, or the own one", body = ErrorBody),
        (status = 429, description = "daily_limit_reached: 20 searches in the day of the account", body = ErrorBody),
    )
)]
async fn search_catalogue_broker(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    body: Result<Json<CatalogueCreciBody>, JsonRejection>,
) -> Result<Json<CatalogueBrokerResponse>, UseCaseError> {
    let found = desk.search(&actor, || Ok(body?.0.into())).await?;
    let data = CatalogueBrokerDto::from(&found);
    Ok(Json(CatalogueBrokerResponse { data }))
}
