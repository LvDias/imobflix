pub mod dto;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    DeveloperListResponse, DeveloperResponse, DevelopmentErrorBody, DevelopmentHistoryListResponse,
    DevelopmentListResponse, DevelopmentResponse, DevelopmentVersionQuery, ListDevelopersQuery,
    ListDevelopmentsQuery, PriceListNoticeListResponse, RegisterDevelopmentBody,
    RemovedDevelopmentListResponse, RenameDeveloperBody, UpdateDevelopmentBody,
};
use super::property::dto::{PropertyPageQuery, PropertyPlacesResponse};
use super::property::page;
use crate::application::usecases::development::get::{
    GetDevelopmentRequest, GetDevelopmentUseCase,
};
use crate::application::usecases::development::list::{
    ListDevelopmentsRequest, ListDevelopmentsUseCase,
};
use crate::application::usecases::development::list_developers::{
    ListDevelopersRequest, ListDevelopersUseCase,
};
use crate::application::usecases::development::list_history::{
    ListDevelopmentHistoryRequest, ListDevelopmentHistoryUseCase,
};
use crate::application::usecases::development::list_places::ListDevelopmentPlacesUseCase;
use crate::application::usecases::development::list_removed::{
    ListRemovedDevelopmentsRequest, ListRemovedDevelopmentsUseCase,
};
use crate::application::usecases::development::register::RegisterDevelopmentUseCase;
use crate::application::usecases::development::remove::{
    RemoveDevelopmentRequest, RemoveDevelopmentUseCase,
};
use crate::application::usecases::development::rename_developer::RenameDeveloperUseCase;
use crate::application::usecases::development::restore::{
    RestoreDevelopmentRequest, RestoreDevelopmentUseCase,
};
use crate::application::usecases::development::update::UpdateDevelopmentUseCase;
use crate::application::usecases::development::{
    DevelopmentAttempt, DevelopmentDesk, DevelopmentDetails,
};
use crate::application::usecases::photo::PhotoView;
use crate::application::usecases::photo::list_covers::{ListCoversRequest, ListCoversUseCase};
use crate::application::usecases::price_list::list_notices::{
    ListPriceListNoticesRequest, ListPriceListNoticesUseCase,
};
use crate::application::usecases::property::{READ, WRITE};
use crate::context::PropertiesContext;
use crate::enterprise::entities::PricedPlan;
use crate::enterprise::value_objects::PhotoKind;
use crate::infra::database::{
    PostgresDevelopmentRepository, PostgresFloorPlanRepository, PostgresPriceListRepository,
};

#[derive(OpenApi)]
#[openapi(paths(
    list_developments,
    register_development,
    list_development_places,
    list_removed_developments,
    list_price_list_notices,
    get_development,
    update_development,
    remove_development,
    restore_development,
    list_development_history,
    list_developers,
    rename_developer
))]
pub struct ApiDoc;

#[derive(Clone)]
struct DevelopmentState {
    list: Arc<ListDevelopmentsUseCase>,
    register: Arc<RegisterDevelopmentUseCase>,
    list_places: Arc<ListDevelopmentPlacesUseCase>,
    list_removed: Arc<ListRemovedDevelopmentsUseCase>,
    list_notices: Arc<ListPriceListNoticesUseCase>,
    get: Arc<GetDevelopmentUseCase>,
    update: Arc<UpdateDevelopmentUseCase>,
    remove: Arc<RemoveDevelopmentUseCase>,
    restore: Arc<RestoreDevelopmentUseCase>,
    list_history: Arc<ListDevelopmentHistoryUseCase>,
    list_developers: Arc<ListDevelopersUseCase>,
    rename_developer: Arc<RenameDeveloperUseCase>,
    list_covers: Arc<ListCoversUseCase>,
}

impl DevelopmentState {
    async fn shown(
        &self,
        actor: &Actor,
        details: DevelopmentDetails,
    ) -> Result<Json<DevelopmentResponse>, UseCaseError> {
        let plans = &details.stored.floor_plans;
        let covers = floor_plan_covers(&self.list_covers, actor, plans).await?;
        Ok(Json(DevelopmentResponse::new(details, covers)))
    }

    async fn answered(
        &self,
        actor: &Actor,
        status: StatusCode,
        attempt: DevelopmentAttempt,
    ) -> Result<Response, UseCaseError> {
        Ok(match attempt {
            DevelopmentAttempt::Saved(details) => {
                (status, self.shown(actor, *details).await?).into_response()
            }
            DevelopmentAttempt::SameName(same) => {
                let body = DevelopmentErrorBody::from(same);
                (StatusCode::CONFLICT, Json(body)).into_response()
            }
        })
    }
}

pub async fn floor_plan_covers(
    list_covers: &ListCoversUseCase,
    actor: &Actor,
    plans: &[PricedPlan],
) -> Result<HashMap<Uuid, PhotoView>, UseCaseError> {
    let with_photos = plans.iter().filter(|plan| plan.photos_count > 0);
    let request = ListCoversRequest {
        kind: PhotoKind::FloorPlan,
        ids: with_photos
            .map(|plan| plan.floor_plan.record().id)
            .collect(),
    };
    Ok(list_covers.handle(actor, request).await?.data)
}

pub fn desk(context: &PropertiesContext) -> DevelopmentDesk {
    let pool = &context.pool;
    DevelopmentDesk {
        property_desk: super::property::desk(context),
        development_repository: Arc::new(PostgresDevelopmentRepository::new(
            pool.clone(),
            context.reserved_deals.clone(),
        )),
        floor_plan_repository: Arc::new(PostgresFloorPlanRepository::new(pool.clone())),
        price_list_repository: Arc::new(PostgresPriceListRepository::new(pool.clone())),
        storage: context.storage.clone(),
    }
}

pub fn router(desk: DevelopmentDesk, list_covers: Arc<ListCoversUseCase>) -> Router {
    let state = DevelopmentState {
        list: Arc::new(ListDevelopmentsUseCase::new(desk.clone())),
        register: Arc::new(RegisterDevelopmentUseCase::new(desk.clone())),
        list_places: Arc::new(ListDevelopmentPlacesUseCase::new(desk.clone())),
        list_removed: Arc::new(ListRemovedDevelopmentsUseCase::new(desk.clone())),
        list_notices: Arc::new(ListPriceListNoticesUseCase::new(desk.clone())),
        get: Arc::new(GetDevelopmentUseCase::new(desk.clone())),
        update: Arc::new(UpdateDevelopmentUseCase::new(desk.clone())),
        remove: Arc::new(RemoveDevelopmentUseCase::new(desk.clone())),
        restore: Arc::new(RestoreDevelopmentUseCase::new(desk.clone())),
        list_history: Arc::new(ListDevelopmentHistoryUseCase::new(desk.clone())),
        list_developers: Arc::new(ListDevelopersUseCase::new(desk.clone())),
        rename_developer: Arc::new(RenameDeveloperUseCase::new(desk)),
        list_covers,
    };
    Router::new()
        .route(
            "/developments",
            get(list_developments).post(register_development),
        )
        .route("/developments/places", get(list_development_places))
        .route("/developments/removed", get(list_removed_developments))
        .route(
            "/developments/price-list-notices",
            get(list_price_list_notices),
        )
        .route(
            "/developments/{id}",
            get(get_development)
                .patch(update_development)
                .delete(remove_development),
        )
        .route("/developments/{id}/restoration", post(restore_development))
        .route("/developments/{id}/history", get(list_development_history))
        .route("/developers", get(list_developers))
        .route("/developers/{id}", put(rename_developer))
        .with_state(state)
}

pub fn found<T>(ids: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("development"))
}

#[utoipa::path(
    get,
    path = "/developments",
    tag = "development",
    operation_id = "listDevelopments",
    params(ListDevelopmentsQuery),
    responses(
        (status = 200, description = "By the last change unless sort says otherwise; without price or delivery, last. bedrooms_from, price_from and price_to have to match in the same floor plan, never an unavailable one. City needs state and district needs city", body = DevelopmentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_developments(
    State(state): State<DevelopmentState>,
    actor: Actor,
    query: Result<Query<ListDevelopmentsQuery>, QueryRejection>,
) -> Result<Json<DevelopmentListResponse>, UseCaseError> {
    actor.require(READ)?;
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let filter = query.into();
    let request = ListDevelopmentsRequest { page, filter };
    let found = state.list.handle(&actor, request).await?;
    let ids = found.data.iter().map(|one| one.development.record().id);
    let request = ListCoversRequest {
        kind: PhotoKind::Development,
        ids: ids.collect(),
    };
    let covers = state.list_covers.handle(&actor, request).await?.data;
    let response = DevelopmentListResponse::new(found.data, covers, found.today, found.meta);
    Ok(Json(response))
}

#[utoipa::path(
    post,
    path = "/developments",
    tag = "development",
    operation_id = "registerDevelopment",
    request_body = RegisterDevelopmentBody,
    responses(
        (status = 201, description = "Registered. Its developer is the one of the account with this name, or a new one", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "same_name, never because of a removed one: ask, and send accepts_same_name to register it anyway", body = DevelopmentErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn register_development(
    State(state): State<DevelopmentState>,
    actor: Actor,
    body: Result<Json<RegisterDevelopmentBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    actor.require(WRITE)?;
    let Json(body) = body?;
    let saved = state.register.handle(&actor, body.into()).await?;
    state
        .answered(&actor, StatusCode::CREATED, saved.data)
        .await
}

#[utoipa::path(
    get,
    path = "/developments/places",
    tag = "development",
    operation_id = "listDevelopmentPlaces",
    responses(
        (status = 200, description = "States, cities and districts of the developments, in alphabetical order", body = PropertyPlacesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_development_places(
    State(state): State<DevelopmentState>,
    actor: Actor,
) -> Result<Json<PropertyPlacesResponse>, UseCaseError> {
    actor.require(READ)?;
    let places = state.list_places.handle(&actor).await?;
    Ok(Json(places.data.into()))
}

#[utoipa::path(
    get,
    path = "/developments/removed",
    tag = "development",
    operation_id = "listRemovedDevelopments",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "The removed ones the person may restore, the latest first", body = RemovedDevelopmentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_removed_developments(
    State(state): State<DevelopmentState>,
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<RemovedDevelopmentListResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let request = ListRemovedDevelopmentsRequest { page: page(query)? };
    let removed = state.list_removed.handle(&actor, request).await?;
    let response = RemovedDevelopmentListResponse::new(removed.data, removed.meta);
    Ok(Json(response))
}

#[utoipa::path(
    get,
    path = "/developments/price-list-notices",
    tag = "development",
    operation_id = "listPriceListNotices",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "The price lists that end in up to 5 days or already ended, by the last day. None with a newer list, or when every floor plan is unavailable", body = PriceListNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_price_list_notices(
    State(state): State<DevelopmentState>,
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PriceListNoticeListResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = ListPriceListNoticesRequest { page: page(query)? };
    let found = state.list_notices.handle(&actor, request).await?;
    let response = PriceListNoticeListResponse::new(found.data, found.today, found.meta);
    Ok(Json(response))
}

#[utoipa::path(
    get,
    path = "/developments/{id}",
    tag = "development",
    operation_id = "getDevelopment",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "With its floor plans, their prices and the calculated ranges", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_development(
    State(state): State<DevelopmentState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DevelopmentResponse>, UseCaseError> {
    actor.require(READ)?;
    let id = found(ids)?;
    let request = GetDevelopmentRequest { id };
    let development = state.get.handle(&actor, request).await?;
    state.shown(&actor, development.data).await
}

#[utoipa::path(
    patch,
    path = "/developments/{id}",
    tag = "development",
    operation_id = "updateDevelopment",
    params(("id" = Uuid, Path)),
    request_body = UpdateDevelopmentBody,
    responses(
        (status = 200, description = "Saved. No deal changes", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. same_name, never because of a removed one: ask, and send accepts_same_name to save it anyway", body = DevelopmentErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_development(
    State(state): State<DevelopmentState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateDevelopmentBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    actor.require(WRITE)?;
    let id = found(ids)?;
    let Json(body) = body?;
    let saved = state.update.handle(&actor, body.request(id)?).await?;
    state.answered(&actor, StatusCode::OK, saved.data).await
}

#[utoipa::path(
    delete,
    path = "/developments/{id}",
    tag = "development",
    operation_id = "removeDevelopment",
    params(("id" = Uuid, Path), DevelopmentVersionQuery),
    responses(
        (status = 204, description = "Removed with its floor plans, price lists and photos, which come back with it. The deals keep the text they have"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first; refused: a unit of it is reserved", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_development(
    State(state): State<DevelopmentState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<DevelopmentVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    let id = found(ids)?;
    let Query(DevelopmentVersionQuery { version }) = query?;
    let request = RemoveDevelopmentRequest { id, version };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/developments/{id}/restoration",
    tag = "development",
    operation_id = "restoreDevelopment",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Back in the list, as it was", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn restore_development(
    State(state): State<DevelopmentState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DevelopmentResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let id = found(ids)?;
    let request = RestoreDevelopmentRequest { id };
    let restored = state.restore.handle(&actor, request).await?;
    state.shown(&actor, restored.data).await
}

#[utoipa::path(
    get,
    path = "/developments/{id}/history",
    tag = "development",
    operation_id = "listDevelopmentHistory",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The latest first. Never a text nor a price", body = DevelopmentHistoryListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_development_history(
    State(state): State<DevelopmentState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<DevelopmentHistoryListResponse>, UseCaseError> {
    actor.require(READ)?;
    let id = found(ids)?;
    let page = page(query)?;
    let request = ListDevelopmentHistoryRequest { id, page };
    let history = state.list_history.handle(&actor, request).await?;
    let response = DevelopmentHistoryListResponse::new(history.data, history.meta);
    Ok(Json(response))
}

#[utoipa::path(
    get,
    path = "/developers",
    tag = "development",
    operation_id = "listDevelopers",
    params(ListDevelopersQuery),
    responses(
        (status = 200, description = "The ones of some development that was not removed, in alphabetical order", body = DeveloperListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_developers(
    State(state): State<DevelopmentState>,
    actor: Actor,
    query: Result<Query<ListDevelopersQuery>, QueryRejection>,
) -> Result<Json<DeveloperListResponse>, UseCaseError> {
    actor.require(READ)?;
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let text = query.text;
    let request = ListDevelopersRequest { text, page };
    let developers = state.list_developers.handle(&actor, request).await?;
    let response = DeveloperListResponse::new(developers.data, developers.meta);
    Ok(Json(response))
}

#[utoipa::path(
    put,
    path = "/developers/{id}",
    tag = "development",
    operation_id = "renameDeveloper",
    params(("id" = Uuid, Path)),
    request_body = RenameDeveloperBody,
    responses(
        (status = 200, description = "Renamed in every development of it, the removed ones too, which developments_count leaves out. The deals keep the text they have", body = DeveloperResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: another developer has this name, and nothing is joined", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn rename_developer(
    State(state): State<DevelopmentState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RenameDeveloperBody>, JsonRejection>,
) -> Result<Json<DeveloperResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let id = found(ids)?;
    let Json(body) = body?;
    let renamed = state.rename_developer.handle(&actor, body.request(id));
    Ok(Json(renamed.await?.data.into()))
}
