mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{PropertyAdTextsResponse, RemovePropertyAdTextQuery, SavePropertyAdTextBody};
use super::options::PropertyAdChannelDto;
use super::property::{desk, property_id};
use crate::application::usecases::ad_text::AdTextDesk;
use crate::application::usecases::ad_text::list::ListAdTextsUseCase;
use crate::application::usecases::ad_text::remove::RemoveAdTextUseCase;
use crate::application::usecases::ad_text::save::{SaveAdTextRequest, SaveAdTextUseCase};
use crate::context::PropertiesContext;
use crate::infra::database::PostgresAdTextRepository;

#[derive(OpenApi)]
#[openapi(paths(list_property_ad_texts, save_property_ad_text, remove_property_ad_text))]
pub struct ApiDoc;

#[derive(Clone)]
struct AdTextState {
    list: Arc<ListAdTextsUseCase>,
    save: Arc<SaveAdTextUseCase>,
    remove: Arc<RemoveAdTextUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = AdTextDesk {
        property_desk: desk(context),
        ad_text_repository: Arc::new(PostgresAdTextRepository::new(context.write_door())),
    };
    Router::new()
        .route("/properties/{id}/ad-texts", get(list_property_ad_texts))
        .route(
            "/properties/{id}/ad-texts/{channel}",
            put(save_property_ad_text).delete(remove_property_ad_text),
        )
        .with_state(AdTextState {
            list: Arc::new(ListAdTextsUseCase::new(desk.clone())),
            save: Arc::new(SaveAdTextUseCase::new(desk.clone())),
            remove: Arc::new(RemoveAdTextUseCase::new(desk)),
        })
}

#[utoipa::path(
    get,
    path = "/properties/{id}/ad-texts",
    tag = "property",
    operation_id = "listPropertyAdTexts",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The texts that the broker copies to each channel, with what to check in each one", body = PropertyAdTextsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, only seen by its overview, or the texts are turned off", body = ErrorBody),
    )
)]
async fn list_property_ad_texts(
    State(state): State<AdTextState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyAdTextsResponse>, UseCaseError> {
    let id = property_id(id)?;
    let texts = state.list.handle(&actor, id).await?;
    Ok(Json(texts.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/ad-texts/{channel}",
    tag = "property",
    operation_id = "savePropertyAdText",
    params(("id" = Uuid, Path), ("channel" = PropertyAdChannelDto, Path)),
    request_body = SavePropertyAdTextBody,
    responses(
        (status = 200, description = "Saved, with every text of the property. The same text for the same source_hash, sent again, writes nothing", body = PropertyAdTextsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or property:write, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, a channel that does not exist, or the texts are turned off", body = ErrorBody),
        (status = 409, description = "conflict: the text or the property changed meanwhile. refused, with the message to show: the property takes no texts any more", body = ErrorBody),
        (status = 422, description = "Field text: empty or longer than the channel takes", body = ErrorBody),
    )
)]
async fn save_property_ad_text(
    State(state): State<AdTextState>,
    actor: Actor,
    ids: Result<Path<(Uuid, PropertyAdChannelDto)>, PathRejection>,
    body: Result<Json<SavePropertyAdTextBody>, JsonRejection>,
) -> Result<Json<PropertyAdTextsResponse>, UseCaseError> {
    let Path((property_id, channel)) = ids.map_err(|_| UseCaseError::NotFound("property"))?;
    let Json(body) = body?;
    let request = SaveAdTextRequest {
        property_id,
        channel: channel.into(),
        version: body.version,
        source_hash: body.source_hash,
        text: body.text,
    };
    let texts = state.save.handle(&actor, request).await?;
    Ok(Json(texts.into()))
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/ad-texts/{channel}",
    tag = "property",
    operation_id = "removePropertyAdText",
    params(("id" = Uuid, Path), ("channel" = PropertyAdChannelDto, Path), RemovePropertyAdTextQuery),
    responses(
        (status = 200, description = "The texts that are left. Without a text in the channel, also sent again, nothing is written", body = PropertyAdTextsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or property:write, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, a channel that does not exist, or the texts are turned off", body = ErrorBody),
        (status = 409, description = "conflict: somebody else saved it first. refused, with the message to show: the property takes no texts any more", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_property_ad_text(
    State(state): State<AdTextState>,
    actor: Actor,
    ids: Result<Path<(Uuid, PropertyAdChannelDto)>, PathRejection>,
    query: Result<Query<RemovePropertyAdTextQuery>, QueryRejection>,
) -> Result<Json<PropertyAdTextsResponse>, UseCaseError> {
    let Path((property_id, channel)) = ids.map_err(|_| UseCaseError::NotFound("property"))?;
    let Query(query) = query?;
    let removed = state
        .remove
        .handle(&actor, property_id, channel.into(), query.version);
    Ok(Json(removed.await?.into()))
}
