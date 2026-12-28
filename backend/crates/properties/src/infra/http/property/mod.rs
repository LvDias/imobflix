pub mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ChangePropertyCaptorBody, ListPropertiesQuery, PropertyArrivalResponse,
    PropertyCaptorListResponse, PropertyHistoryListResponse, PropertyListResponse,
    PropertyMatchListResponse, PropertyMatchesBody, PropertyOverviewResponse, PropertyPageQuery,
    PropertyPlacesResponse, PropertyPriceChangeListResponse, PropertyResponse,
    RegisterPropertyBody, RemovePropertyQuery, RemovedPropertyListResponse, SetPropertyStatusBody,
    UpdatePropertyBody, WithCover,
};
use crate::application::usecases::photo::list_covers::{ListCoversRequest, ListCoversUseCase};
use crate::application::usecases::property::arrival::PropertyArrivalUseCase;
use crate::application::usecases::property::change_captor::{
    ChangeCaptorRequest, ChangeCaptorUseCase,
};
use crate::application::usecases::property::get::{GetPropertyRequest, GetPropertyUseCase};
use crate::application::usecases::property::get_overview::{
    GetPropertyOverviewRequest, GetPropertyOverviewUseCase,
};
use crate::application::usecases::property::list::ListPropertiesUseCase;
use crate::application::usecases::property::list_captors::ListCaptorsUseCase;
use crate::application::usecases::property::list_history::{
    ListPropertyHistoryRequest, ListPropertyHistoryUseCase,
};
use crate::application::usecases::property::list_matches::ListPropertyMatchesUseCase;
use crate::application::usecases::property::list_places::ListPlacesUseCase;
use crate::application::usecases::property::list_price_changes::{
    ListPriceChangesRequest, ListPriceChangesUseCase,
};
use crate::application::usecases::property::list_removed::{
    ListRemovedPropertiesRequest, ListRemovedPropertiesUseCase,
};
use crate::application::usecases::property::register::RegisterPropertyUseCase;
use crate::application::usecases::property::remove::{
    RemovePropertyRequest, RemovePropertyUseCase,
};
use crate::application::usecases::property::restore::{
    RestorePropertyRequest, RestorePropertyUseCase,
};
use crate::application::usecases::property::search::SearchPropertiesUseCase;
use crate::application::usecases::property::set_status::{
    SetPropertyStatusRequest, SetPropertyStatusUseCase,
};
use crate::application::usecases::property::update::{
    UpdatePropertyRequest, UpdatePropertyUseCase,
};
use crate::application::usecases::property::{ListedProperty, PropertyDesk};
use crate::context::PropertiesContext;
use crate::enterprise::value_objects::PhotoKind;
use crate::infra::database::PostgresPropertyRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_properties,
    search_properties,
    register_property,
    list_property_places,
    list_property_captors,
    list_property_matches,
    list_removed_properties,
    get_property,
    get_property_overview,
    get_property_arrival,
    review_property_arrival,
    update_property,
    remove_property,
    set_property_status,
    change_property_captor,
    list_property_price_changes,
    list_property_history,
    restore_property
))]
pub struct ApiDoc;

#[derive(Clone)]
struct PropertyState {
    list_covers: Arc<ListCoversUseCase>,
    list: Arc<ListPropertiesUseCase>,
    search: Arc<SearchPropertiesUseCase>,
    owner_search_enabled: bool,
    register: Arc<RegisterPropertyUseCase>,
    list_places: Arc<ListPlacesUseCase>,
    list_captors: Arc<ListCaptorsUseCase>,
    list_matches: Arc<ListPropertyMatchesUseCase>,
    list_removed: Arc<ListRemovedPropertiesUseCase>,
    get: Arc<GetPropertyUseCase>,
    get_overview: Arc<GetPropertyOverviewUseCase>,
    arrival: Arc<PropertyArrivalUseCase>,
    update: Arc<UpdatePropertyUseCase>,
    remove: Arc<RemovePropertyUseCase>,
    set_status: Arc<SetPropertyStatusUseCase>,
    change_captor: Arc<ChangeCaptorUseCase>,
    list_price_changes: Arc<ListPriceChangesUseCase>,
    list_history: Arc<ListPropertyHistoryUseCase>,
    restore: Arc<RestorePropertyUseCase>,
}

pub fn desk(context: &PropertiesContext) -> PropertyDesk {
    PropertyDesk::new(
        Arc::new(PostgresPropertyRepository::new(context.write_door())),
        context.members.clone(),
    )
    .with_referrals(context.referrals_enabled)
}

pub fn router(context: &PropertiesContext, list_covers: Arc<ListCoversUseCase>) -> Router {
    let desk = desk(context);
    let state = PropertyState {
        list_covers,
        list: Arc::new(ListPropertiesUseCase::new(desk.clone())),
        search: Arc::new(SearchPropertiesUseCase::new(
            ListPropertiesUseCase::new(desk.clone()),
            context.owners.clone(),
        )),
        owner_search_enabled: context.owner_search_enabled,
        register: Arc::new(RegisterPropertyUseCase::new(desk.clone())),
        list_places: Arc::new(ListPlacesUseCase::new(desk.clone())),
        list_captors: Arc::new(ListCaptorsUseCase::new(desk.clone())),
        list_matches: Arc::new(ListPropertyMatchesUseCase::new(desk.clone())),
        list_removed: Arc::new(ListRemovedPropertiesUseCase::new(desk.clone())),
        get: Arc::new(GetPropertyUseCase::new(desk.clone())),
        get_overview: Arc::new(GetPropertyOverviewUseCase::new(desk.clone())),
        arrival: Arc::new(PropertyArrivalUseCase::new(desk.clone())),
        update: Arc::new(UpdatePropertyUseCase::new(desk.clone())),
        remove: Arc::new(RemovePropertyUseCase::new(desk.clone())),
        set_status: Arc::new(SetPropertyStatusUseCase::new(desk.clone())),
        change_captor: Arc::new(ChangeCaptorUseCase::new(desk.clone())),
        list_price_changes: Arc::new(ListPriceChangesUseCase::new(desk.clone())),
        list_history: Arc::new(ListPropertyHistoryUseCase::new(
            desk.clone(),
            context.owners.clone(),
        )),
        restore: Arc::new(RestorePropertyUseCase::new(desk)),
    };
    Router::new()
        .route("/properties", get(list_properties).post(register_property))
        .route("/properties/places", get(list_property_places))
        .route("/properties/captors", get(list_property_captors))
        .route("/properties/matches", post(list_property_matches))
        .route("/properties/searches", post(search_properties))
        .route("/properties/removed", get(list_removed_properties))
        .route(
            "/properties/{id}",
            get(get_property)
                .patch(update_property)
                .delete(remove_property),
        )
        .route("/properties/{id}/overview", get(get_property_overview))
        .route("/properties/{id}/arrival", get(get_property_arrival))
        .route(
            "/properties/{id}/arrival/reviewed",
            post(review_property_arrival),
        )
        .route("/properties/{id}/status", put(set_property_status))
        .route("/properties/{id}/captor", put(change_property_captor))
        .route(
            "/properties/{id}/price-changes",
            get(list_property_price_changes),
        )
        .route("/properties/{id}/history", get(list_property_history))
        .route("/properties/{id}/restoration", post(restore_property))
        .with_state(state)
}

pub fn property_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("property"))
}

pub fn page(
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<PageRequest, UseCaseError> {
    let Query(query) = query?;
    PageRequest::new(query.page, query.per_page)
}

#[utoipa::path(
    get,
    path = "/properties",
    tag = "property",
    operation_id = "listProperties",
    params(ListPropertiesQuery),
    responses(
        (status = 200, description = "By the last change unless sort says otherwise; without price or area, last. Without status: available and reserved. Prices and their order need purpose, city needs state and district needs city", body = PropertyListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_properties(
    State(state): State<PropertyState>,
    actor: Actor,
    query: Result<Query<ListPropertiesQuery>, QueryRejection>,
) -> Result<Json<PropertyListResponse>, UseCaseError> {
    let Query(query) = query?;
    let response = state.list.handle(&actor, query.into_request()?).await?;
    let rows = with_covers(&state.list_covers, &actor, response.data).await?;
    Ok(Json(PropertyListResponse::new(rows, response.meta)))
}

#[utoipa::path(
    post,
    path = "/properties/searches",
    tag = "property",
    operation_id = "searchProperties",
    description = "listProperties, whose text is also compared with the name of the owners, as in the list of contacts. Only of the owners that the person sees as contacts, in the properties that they see whole: nothing says whether there are others. The text is in the body because it may be a name",
    request_body = ListPropertiesQuery,
    responses(
        (status = 200, description = "As in listProperties", body = PropertyListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "This search or the properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn search_properties(
    State(state): State<PropertyState>,
    actor: Actor,
    body: Result<Json<ListPropertiesQuery>, JsonRejection>,
) -> Result<Json<PropertyListResponse>, UseCaseError> {
    // Without the route, /properties/{id} would answer 405 for it.
    if !state.owner_search_enabled {
        return Err(UseCaseError::NotFound("route"));
    }
    let Json(body) = body?;
    let response = state.search.handle(&actor, body.into_request()?).await?;
    let rows = with_covers(&state.list_covers, &actor, response.data).await?;
    Ok(Json(PropertyListResponse::new(rows, response.meta)))
}

pub async fn with_covers(
    list_covers: &ListCoversUseCase,
    actor: &Actor,
    properties: Vec<ListedProperty>,
) -> Result<Vec<WithCover>, UseCaseError> {
    let ids = properties.iter().map(|row| row.stored.property.record().id);
    let request = ListCoversRequest {
        kind: PhotoKind::Property,
        ids: ids.collect(),
    };
    let mut covers = list_covers.handle(actor, request).await?.data;
    let rows = properties.into_iter().map(|row| {
        let cover = covers.remove(&row.stored.property.record().id);
        (row, cover)
    });
    Ok(rows.collect())
}

#[utoipa::path(
    post,
    path = "/properties",
    tag = "property",
    operation_id = "registerProperty",
    request_body = RegisterPropertyBody,
    responses(
        (status = 201, description = "Registered", body = PropertyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet; in an agency also without customer:document, because who registers becomes the captor", body = ErrorBody),
        (status = 404, description = "Properties are turned off, the account is an agency and they are turned off for it, or in an agency the action_id is of another person", body = ErrorBody),
        (status = 409, description = "refused, in an agency: what the person may do changed meanwhile, with the message to show. Nothing was saved", body = ErrorBody),
        (status = 422, description = "Invalid field, or one that the category or the purpose does not have", body = ErrorBody),
    )
)]
async fn register_property(
    State(state): State<PropertyState>,
    actor: Actor,
    body: Result<Json<RegisterPropertyBody>, JsonRejection>,
) -> Result<(StatusCode, Json<PropertyResponse>), UseCaseError> {
    let Json(body) = body?;
    let request = body.request()?;
    let response = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/properties/places",
    tag = "property",
    operation_id = "listPropertyPlaces",
    responses(
        (status = 200, description = "States, cities and districts of the properties, in alphabetical order", body = PropertyPlacesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_property_places(
    State(state): State<PropertyState>,
    actor: Actor,
) -> Result<Json<PropertyPlacesResponse>, UseCaseError> {
    let response = state.list_places.handle(&actor).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/captors",
    tag = "property",
    operation_id = "listPropertyCaptors",
    responses(
        (status = 200, description = "Who captures at least one of the properties that the person sees, by name. Empty in an individual account", body = PropertyCaptorListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_property_captors(
    State(state): State<PropertyState>,
    actor: Actor,
) -> Result<Json<PropertyCaptorListResponse>, UseCaseError> {
    let response = state.list_captors.handle(&actor).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/matches",
    tag = "property",
    operation_id = "listPropertyMatches",
    request_body = PropertyMatchesBody,
    responses(
        (status = 200, description = "At most 5 properties with the same address; ask before saving the location. Saving is never refused by it", body = PropertyMatchListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn list_property_matches(
    State(state): State<PropertyState>,
    actor: Actor,
    body: Result<Json<PropertyMatchesBody>, JsonRejection>,
) -> Result<Json<PropertyMatchListResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = body.into();
    let response = state.list_matches.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/removed",
    tag = "property",
    operation_id = "listRemovedProperties",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "The removed ones the person may restore, the latest first", body = RemovedPropertyListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_removed_properties(
    State(state): State<PropertyState>,
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<RemovedPropertyListResponse>, UseCaseError> {
    let request = ListRemovedPropertiesRequest { page: page(query)? };
    let response = state.list_removed.handle(&actor, request).await?;
    Ok(Json(RemovedPropertyListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    get,
    path = "/properties/{id}",
    tag = "property",
    operation_id = "getProperty",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = PropertyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn get_property(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = GetPropertyRequest { id };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/overview",
    tag = "property",
    operation_id = "getPropertyOverview",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "For the team of an agency. Who sees only this reads getProperty and every other route of the property as 404", body = PropertyOverviewResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, of another broker, or the account is not an agency", body = ErrorBody),
    )
)]
async fn get_property_overview(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyOverviewResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = GetPropertyOverviewRequest { id };
    let response = state.get_overview.handle(&actor, request).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    patch,
    path = "/properties/{id}",
    tag = "property",
    operation_id = "updateProperty",
    params(("id" = Uuid, Path)),
    request_body = UpdatePropertyBody,
    responses(
        (status = 200, description = "Saved", body = PropertyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: it has a rental in force and would not be for rent any more. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Invalid field; on accepts_loss, the change drops data; on purpose, the status has to change first", body = ErrorBody),
    )
)]
async fn update_property(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdatePropertyBody>, JsonRejection>,
) -> Result<Json<PropertyResponse>, UseCaseError> {
    let id = property_id(id)?;
    let Json(body) = body?;
    let request = UpdatePropertyRequest {
        id,
        version: body.version,
        accepts_loss: body.accepts_loss,
        changes: body.changes()?,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/properties/{id}",
    tag = "property",
    operation_id = "removeProperty",
    params(("id" = Uuid, Path), RemovePropertyQuery),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or registered by someone else", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: it has a rental in force, or money of a rental to transfer or to return. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_property(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RemovePropertyQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    let id = property_id(id)?;
    let Query(query) = query?;
    let request = RemovePropertyRequest {
        id,
        version: query.version,
    };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/properties/{id}/status",
    tag = "property",
    operation_id = "setPropertyStatus",
    params(("id" = Uuid, Path)),
    request_body = SetPropertyStatusBody,
    responses(
        (status = 200, description = "Saved", body = PropertyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: with a rental in force it is only rented or sold. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "The status does not fit the purpose", body = ErrorBody),
    )
)]
async fn set_property_status(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SetPropertyStatusBody>, JsonRejection>,
) -> Result<Json<PropertyResponse>, UseCaseError> {
    let id = property_id(id)?;
    let Json(body) = body?;
    let request = SetPropertyStatusRequest {
        id,
        version: body.version,
        status: body.status.into(),
    };
    let response = state.set_status.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/captor",
    tag = "property",
    operation_id = "changePropertyCaptor",
    params(("id" = Uuid, Path)),
    request_body = ChangePropertyCaptorBody,
    responses(
        (status = 200, description = "Saved, or already of this captor. The one before stops reading the owner, the address and the files at once", body = PropertyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only the owner and the admins of an agency, and not in the own property of a broker", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the property or the person who receives it changed after the page was read. refused: the data of the owner was anonymized, or what the person may do changed meanwhile, with the message to show", body = ErrorBody),
        (status = 422, description = "member_id: not an owner, an admin or a broker who is active in this account", body = ErrorBody),
    )
)]
async fn change_property_captor(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ChangePropertyCaptorBody>, JsonRejection>,
) -> Result<Json<PropertyResponse>, UseCaseError> {
    let id = property_id(id)?;
    let Json(body) = body?;
    let request = ChangeCaptorRequest {
        id,
        version: body.version,
        member_id: body.member_id,
    };
    let response = state.change_captor.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/price-changes",
    tag = "property",
    operation_id = "listPropertyPriceChanges",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The latest first", body = PropertyPriceChangeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_price_changes(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyPriceChangeListResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = ListPriceChangesRequest {
        id,
        page: page(query)?,
    };
    let response = state.list_price_changes.handle(&actor, request).await?;
    Ok(Json(PropertyPriceChangeListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/history",
    tag = "property",
    operation_id = "listPropertyHistory",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The latest first", body = PropertyHistoryListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_history(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyHistoryListResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = ListPropertyHistoryRequest {
        id,
        page: page(query)?,
    };
    let response = state.list_history.handle(&actor, request).await?;
    Ok(Json(PropertyHistoryListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/restoration",
    tag = "property",
    operation_id = "restoreProperty",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Restored with the status it had", body = PropertyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Someone else restored it first. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
    )
)]
async fn restore_property(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = RestorePropertyRequest { id };
    let response = state.restore.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/arrival",
    tag = "property",
    operation_id = "getPropertyArrival",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What to check in a property that came with the broker from an agency. data is null when it did not", body = PropertyArrivalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found, properties are turned off, or the account is an agency, where none arrives", body = ErrorBody),
    )
)]
async fn get_property_arrival(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyArrivalResponse>, UseCaseError> {
    let arrival = state.arrival.get(&actor, property_id(id)?).await?;
    Ok(Json(arrival.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/arrival/reviewed",
    tag = "property",
    operation_id = "reviewPropertyArrival",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "The broker checked it. The first time stays"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No property:write", body = ErrorBody),
        (status = 404, description = "Not found, it did not arrive from an agency, properties are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn review_property_arrival(
    State(state): State<PropertyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    state.arrival.review(&actor, property_id(id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}
