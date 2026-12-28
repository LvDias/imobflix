pub mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use time::Duration;
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    BoardQuery, BoardResponse, CreateDealBody, DealListResponse, DealResponse, ListDealsQuery,
    PlaceDealBody, SavedDealResponse, UpdateDealBody,
};
use crate::application::usecases::deal::board::{GetBoardRequest, GetBoardUseCase};
use crate::application::usecases::deal::get::{GetDealRequest, GetDealUseCase};
use crate::application::usecases::deal::list::{ListDealsRequest, ListDealsUseCase};
use crate::application::usecases::deal::place::PlaceDealUseCase;
use crate::application::usecases::deal::register::RegisterDealUseCase;
use crate::application::usecases::deal::remove::{RemoveDealRequest, RemoveDealUseCase};
use crate::application::usecases::deal::update::{UpdateDealRequest, UpdateDealUseCase};
use crate::context::CustomersContext;
use crate::infra::database::{PostgresDealQuery, PostgresDealRepository, PostgresStageRepository};

#[derive(OpenApi)]
#[openapi(paths(
    get_board,
    list_deals,
    get_deal,
    create_deal,
    update_deal,
    place_deal,
    remove_deal
))]
pub struct ApiDoc;

#[derive(Clone)]
struct DealState {
    board: Arc<GetBoardUseCase>,
    list: Arc<ListDealsUseCase>,
    get: Arc<GetDealUseCase>,
    register: Arc<RegisterDealUseCase>,
    update: Arc<UpdateDealUseCase>,
    place: Arc<PlaceDealUseCase>,
    remove: Arc<RemoveDealUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let pool = &context.pool;
    let members = &context.members;
    let stopped_after = Duration::days(context.deal_stopped_after_days);
    let stages = Arc::new(PostgresStageRepository::new(
        pool.clone(),
        context.rent_funnel_enabled,
    ));
    let query = Arc::new(PostgresDealQuery::new(
        pool.clone(),
        context.properties.clone(),
        context.property_lock.clone(),
    ));
    let deals = Arc::new(PostgresDealRepository::new(
        pool.clone(),
        context.encryption.clone(),
        context.property_lock.clone(),
        context.properties.clone(),
    ));
    let state = DealState {
        board: Arc::new(GetBoardUseCase::new(
            stages.clone(),
            query.clone(),
            members.clone(),
            context.property_directory.clone(),
            stopped_after,
        )),
        list: Arc::new(ListDealsUseCase::new(
            query.clone(),
            members.clone(),
            context.property_directory.clone(),
            stopped_after,
        )),
        get: Arc::new(GetDealUseCase::new(
            query,
            members.clone(),
            context.property_directory.clone(),
            stopped_after,
        )),
        register: Arc::new(RegisterDealUseCase::new(
            stages.clone(),
            deals.clone(),
            context.property_directory.clone(),
            context.rent_funnel_enabled,
        )),
        update: Arc::new(UpdateDealUseCase::new(
            stages.clone(),
            deals.clone(),
            members.clone(),
            context.property_directory.clone(),
        )),
        place: Arc::new(PlaceDealUseCase::new(stages.clone(), deals.clone())),
        remove: Arc::new(RemoveDealUseCase::new(stages, deals)),
    };
    Router::new()
        .route("/deals", get(list_deals).post(create_deal))
        .route("/deals/board", get(get_board))
        .route(
            "/deals/{id}",
            get(get_deal).patch(update_deal).delete(remove_deal),
        )
        .route("/deals/{id}/place", post(place_deal))
        .with_state(state)
}

pub fn deal_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("deal"))
}

#[utoipa::path(
    get,
    path = "/deals/board",
    tag = "deal",
    operation_id = "getBoard",
    description = "assignee is a member id, me, or nobody for deals with nobody in charge; source is the one of any lead, or none when it was not informed; property looks in title, development, floor plan and type; customer looks in the name of anyone in the deal",
    params(BoardQuery),
    responses(
        (status = 200, description = "Every stage of one funnel in order, the one of sales when funnel is omitted, with how many deals match and the first 30; the next ones come from listDeals with stage_id, sort=board, per_page=30 and page=2", body = BoardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query, or funnel=rent in an account without a rental funnel", body = ErrorBody),
    )
)]
async fn get_board(
    State(state): State<DealState>,
    actor: Actor,
    query: Result<Query<BoardQuery>, QueryRejection>,
) -> Result<Json<BoardResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = GetBoardRequest {
        search: query.try_into()?,
    };
    let response = state.board.handle(&actor, request).await?;
    Ok(Json(BoardResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/deals",
    tag = "deal",
    operation_id = "listDeals",
    description = "assignee is a member id, me, or nobody for deals with nobody in charge; source is the one of any lead, or none when it was not informed; property looks in title, development, floor plan and type; customer looks in the name of anyone in the deal; stopped=true keeps only the stopped deals; new_leads=true keeps only the open deals of who wrote through a form in the last days and nobody acted on since; property_id is the one of a registered property, and development_id of a development, refused without property:read or while developments are turned off",
    params(ListDealsQuery),
    responses(
        (status = 200, description = "OK; deals without a value or a due date go last. counts says how many are open and closed, in all the pages; funnel keeps the deals of one funnel, and without it come the ones of both; open_first puts the open ones first, the last changed before; longest_waiting is for new_leads", body = DealListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_deals(
    State(state): State<DealState>,
    actor: Actor,
    query: Result<Query<ListDealsQuery>, QueryRejection>,
) -> Result<Json<DealListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListDealsRequest {
        contact_id: query.contact_id,
        property_id: query.property_id,
        development_id: query.development_id,
        stage_id: query.stage_id,
        stopped: query.stopped.unwrap_or_default(),
        new_leads: query.new_leads.unwrap_or_default(),
        sort: query.sort.map(Into::into).unwrap_or_default(),
        page: PageRequest::new(query.page, query.per_page)?,
        search: query.search()?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(DealListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
        counts: response.totals.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/deals/{id}",
    tag = "deal",
    operation_id = "getDeal",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = DealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn get_deal(
    State(state): State<DealState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DealResponse>, UseCaseError> {
    let request = GetDealRequest { id: deal_id(id)? };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(DealResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/deals",
    tag = "deal",
    operation_id = "createDeal",
    request_body = CreateDealBody,
    responses(
        (status = 201, description = "The card at the top of the stage, which is the first one when stage_id is omitted; the caller is in charge. Or the deal of an earlier request with the same action_id, as it is now", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The deal of this action_id was removed, came from somebody else or is no longer seen", body = ErrorBody),
        (status = 409, description = "The action_id already registered a deal with another content", body = ErrorBody),
        (status = 422, description = "Invalid field, a contact that is not registered, a stage that is not open, a stage of the rental funnel while it is turned off or together with a property or development, a property_id that is not registered, was removed or is only for rent, or a development_id or floor_plan_id that is not registered or was removed, or both a property and a development", body = ErrorBody),
    )
)]
async fn create_deal(
    State(state): State<DealState>,
    actor: Actor,
    body: Result<Json<CreateDealBody>, JsonRejection>,
) -> Result<(StatusCode, Json<SavedDealResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state.register.handle(&actor, body.try_into()?).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    patch,
    path = "/deals/{id}",
    tag = "deal",
    operation_id = "updateDeal",
    params(("id" = Uuid, Path)),
    request_body = UpdateDealBody,
    responses(
        (status = 200, description = "Saved, with the new version", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, no workspace yet, fee without deal:close, or contract_url without customer:document", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: the deal, or the property or development being linked, was changed by someone else meanwhile; refused: property, value, fee and parties of a closed deal are locked, and a deal that still has a development takes no property while developments are turned off", body = ErrorBody),
        (status = 422, description = "Invalid field, a property or development in a rental deal, a person in charge who is not a member, a contact that is not registered, a property_id that is not registered, was removed or is only for rent, or a development_id or floor_plan_id that is not registered or was removed, or both a property and a development", body = ErrorBody),
    )
)]
async fn update_deal(
    State(state): State<DealState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateDealBody>, JsonRejection>,
) -> Result<Json<SavedDealResponse>, UseCaseError> {
    let id = deal_id(id)?;
    let Json(body) = body?;
    let request = UpdateDealRequest {
        id,
        version: body.version,
        changes: body.try_into()?,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/deals/{id}/place",
    tag = "deal",
    operation_id = "placeDeal",
    params(("id" = Uuid, Path)),
    request_body = PlaceDealBody,
    responses(
        (status = 200, description = "Moved, with the new version", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, no workspace yet, or the closed stage without deal:close", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: the card changed, or the one above is no longer in that stage; refused: closing, losing and reopening have their own routes, and the message says what to do", body = ErrorBody),
        (status = 422, description = "A stage that does not exist or is of the other funnel, or place and after_deal_id that do not match", body = ErrorBody),
    )
)]
async fn place_deal(
    State(state): State<DealState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<PlaceDealBody>, JsonRejection>,
) -> Result<Json<SavedDealResponse>, UseCaseError> {
    let id = deal_id(id)?;
    let Json(body) = body?;
    let response = state.place.handle(&actor, body.into_request(id)?).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/deals/{id}",
    tag = "deal",
    operation_id = "removeDeal",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The removed deal; its contacts stay", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "refused: a closed deal must be reopened first, in an agency someone else brought its customer, or a broker who left holds it; conflict: changed by someone else meanwhile", body = ErrorBody),
    )
)]
async fn remove_deal(
    State(state): State<DealState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<SavedDealResponse>, UseCaseError> {
    let request = RemoveDealRequest { id: deal_id(id)? };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
