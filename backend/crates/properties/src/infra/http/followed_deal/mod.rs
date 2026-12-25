mod dto;

use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{FollowedDealListResponse, MyFollowedDealListResponse};
use super::property::dto::PropertyPageQuery;
use super::property::{desk, page, property_id};
use crate::application::usecases::followed_deal::list_mine::ListMyFollowedDealsUseCase;
use crate::application::usecases::followed_deal::list_of_property::{
    ListFollowedDealsRequest, ListFollowedDealsUseCase,
};
use crate::context::PropertiesContext;

#[derive(OpenApi)]
#[openapi(paths(list_property_followed_deals, list_followed_deals))]
pub struct ApiDoc;

#[derive(Clone)]
struct FollowedDealState {
    list_of_property: Arc<ListFollowedDealsUseCase>,
    list_mine: Arc<ListMyFollowedDealsUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let (desk, followed_deals) = (desk(context), context.followed_deals.clone());
    Router::new()
        .route(
            "/properties/{id}/followed-deals",
            get(list_property_followed_deals),
        )
        .route("/followed-deals", get(list_followed_deals))
        .with_state(FollowedDealState {
            list_of_property: Arc::new(ListFollowedDealsUseCase::new(
                desk.clone(),
                followed_deals.clone(),
            )),
            list_mine: Arc::new(ListMyFollowedDealsUseCase::new(desk, followed_deals)),
        })
}

#[utoipa::path(
    get,
    path = "/properties/{id}/followed-deals",
    tag = "property",
    operation_id = "listPropertyFollowedDeals",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The deals linked to the property that its captor does not attend, open or ended in the last 30 days, the last that moved first. Empty for a captor who sees every deal of the agency", body = FollowedDealListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or the person is not the captor of this property now", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, of another broker, or the account is not an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_followed_deals(
    State(state): State<FollowedDealState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<FollowedDealListResponse>, UseCaseError> {
    let request = ListFollowedDealsRequest {
        property_id: property_id(id)?,
        page: page(query)?,
    };
    let response = state.list_of_property.handle(&actor, request).await?;
    Ok(Json(FollowedDealListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    get,
    path = "/followed-deals",
    tag = "property",
    operation_id = "listFollowedDeals",
    responses(
        (status = 200, description = "The last 5 that moved, of all the properties that the person captures now, as in listPropertyFollowedDeals. Empty for who captures none, and in an individual account", body = MyFollowedDealListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_followed_deals(
    State(state): State<FollowedDealState>,
    actor: Actor,
) -> Result<Json<MyFollowedDealListResponse>, UseCaseError> {
    let response = state.list_mine.handle(&actor).await?;
    Ok(Json(response.data.into()))
}
