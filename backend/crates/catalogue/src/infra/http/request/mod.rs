#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::people::{CatalogueBrokerDto, CatalogueCreciDto};
use crate::application::door::not_found;
use crate::application::ports::Broker;
use crate::application::repositories::traits::Situation;
use crate::application::usecases::request::{
    AddressRequests, Ask, Opened, ReceivedRequest, Release, SentRequest,
};
use crate::context::CatalogueContext;
use crate::enterprise::entities::{EndCause, Reason, Status};
use crate::infra::database::{PostgresParticipantRepository, PostgresRequestRepository};

#[derive(OpenApi)]
#[openapi(paths(
    ask_for_catalogue_address,
    list_sent_address_requests,
    list_received_address_requests,
    withdraw_address_request,
    release_catalogue_address,
    refuse_address_request,
    end_address_access,
    open_released_address
))]
pub struct ApiDoc;

pub(in crate::infra) fn requests(context: &CatalogueContext) -> AddressRequests {
    AddressRequests::new(
        super::door(context),
        context.ports.clone(),
        Arc::new(PostgresParticipantRepository::new(context.pool.clone())),
        Arc::new(PostgresRequestRepository::new(context.pool.clone())),
    )
}

pub fn router(context: &CatalogueContext) -> Router {
    Router::new()
        .route(
            "/catalogue/offers/{offer_id}/requests",
            post(ask_for_catalogue_address),
        )
        .route("/catalogue/requests/sent", get(list_sent_address_requests))
        .route(
            "/catalogue/requests/received",
            get(list_received_address_requests),
        )
        .route(
            "/catalogue/requests/{id}/withdraw",
            post(withdraw_address_request),
        )
        .route(
            "/catalogue/requests/{id}/release",
            post(release_catalogue_address),
        )
        .route(
            "/catalogue/requests/{id}/refuse",
            post(refuse_address_request),
        )
        .route("/catalogue/requests/{id}/end", post(end_address_access))
        .route(
            "/catalogue/requests/{id}/address",
            post(open_released_address),
        )
        .with_state(requests(context))
}

macro_rules! same_words {
    ($dto:ident = $option:ident { $($variant:ident),+ $(,)? }) => {
        impl From<$option> for $dto {
            fn from(option: $option) -> Self {
                match option {
                    $($option::$variant => Self::$variant),+
                }
            }
        }
    };
}

same_words!(
    AddressRequestReasonDto = Reason {
        Customer,
        Visit,
        Evaluation
    }
);
same_words!(
    AddressRequestStatusDto = Status {
        Open,
        Released,
        Refused,
        Withdrawn,
        Cancelled,
        Ended
    }
);
same_words!(
    AddressRequestEndCauseDto = EndCause {
        Captor,
        OfferClosed,
        AuthorizationOrOwner,
        Address,
        Audience,
        Participation,
        AccountErased,
        Restore,
        Date,
    }
);

impl From<AddressRequestReasonDto> for Reason {
    fn from(dto: AddressRequestReasonDto) -> Self {
        match dto {
            AddressRequestReasonDto::Customer => Self::Customer,
            AddressRequestReasonDto::Visit => Self::Visit,
            AddressRequestReasonDto::Evaluation => Self::Evaluation,
        }
    }
}

impl From<AddressRequestSituationDto> for Situation {
    fn from(dto: AddressRequestSituationDto) -> Self {
        match dto {
            AddressRequestSituationDto::Open => Self::Open,
            AddressRequestSituationDto::Released => Self::Released,
            AddressRequestSituationDto::Closed => Self::Closed,
        }
    }
}

pub(super) fn code(number: i32) -> String {
    format!("IM-{number:04}")
}

fn broker_dto(broker: Broker) -> CatalogueBrokerDto {
    CatalogueBrokerDto {
        professional_name: broker.professional_name,
        creci: CatalogueCreciDto {
            number: broker.creci.number().into(),
            state: broker.creci.state().into(),
            is_company: broker.is_company,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressRequestReasonDto {
    Customer,
    Visit,
    Evaluation,
}

/// `cancelled`: it ended while it was open. `ended`: it ended after it was released.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressRequestStatusDto {
    Open,
    Released,
    Refused,
    Withdrawn,
    Cancelled,
    Ended,
}

/// Only the captor reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressRequestEndCauseDto {
    Captor,
    OfferClosed,
    AuthorizationOrOwner,
    Address,
    Audience,
    Participation,
    AccountErased,
    Restore,
    Date,
}

/// The only two that the asker reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SentRequestEndCauseDto {
    Restore,
    Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressRequestSituationDto {
    Open,
    Released,
    Closed,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "What the asker reads. Why it ended only when it is a restore or the date")]
pub struct SentAddressRequestDto {
    id: Uuid,
    /// Null: the account does not see this offer now. It does not say why.
    offer_id: Option<Uuid>,
    #[schema(example = "IM-0042")]
    code: String,
    /// Null exactly when `offer_id` is null.
    captor: Option<CatalogueBrokerDto>,
    reason: AddressRequestReasonDto,
    status: AddressRequestStatusDto,
    end_cause: Option<SentRequestEndCauseDto>,
    #[serde(with = "time::serde::rfc3339")]
    asked_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    answered_at: Option<OffsetDateTime>,
    /// The last day that it opens.
    #[schema(format = Date)]
    released_until: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    ended_at: Option<OffsetDateTime>,
    /// After a refusal.
    #[schema(format = Date)]
    can_ask_again_on: Option<String>,
    /// E.164. Only while it is released.
    captor_whatsapp: Option<String>,
    /// The days that the address was opened, as 2026-12-27.
    opened_on: Vec<String>,
    version: i64,
}

impl From<SentRequest> for SentAddressRequestDto {
    fn from(SentRequest { request, captor }: SentRequest) -> Self {
        let can_ask_again_on = request.can_ask_again_on();
        let (captor, captor_whatsapp) = captor
            .map(|captor| (broker_dto(captor.broker), captor.whatsapp))
            .unzip();
        Self {
            id: request.id,
            offer_id: captor.is_some().then_some(request.offer_id),
            code: code(request.property_code),
            captor,
            reason: request.reason.into(),
            status: request.status.into(),
            // Any other cause is news of the captor or of the owner.
            end_cause: match request.end_cause {
                Some(EndCause::Restore) => Some(SentRequestEndCauseDto::Restore),
                Some(EndCause::Date) => Some(SentRequestEndCauseDto::Date),
                _ => None,
            },
            asked_at: request.asked_at,
            expires_at: request.expires_at,
            answered_at: request.answered_at,
            released_until: request.released_until.map(|day| day.to_string()),
            ended_at: request.ended_at,
            can_ask_again_on: can_ask_again_on.map(|day| day.to_string()),
            captor_whatsapp: captor_whatsapp.flatten(),
            opened_on: request.opened_on.iter().map(Date::to_string).collect(),
            version: request.version,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SentAddressRequestResponse {
    data: SentAddressRequestDto,
}

#[derive(Serialize, ToSchema)]
pub struct SentAddressRequestPageResponse {
    data: Vec<SentAddressRequestDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the captor reads. The name and the CRECI are the ones of the day it was asked"
)]
pub struct ReceivedAddressRequestDto {
    id: Uuid,
    /// Null: the property was removed or erased.
    property_id: Option<Uuid>,
    property_title: Option<String>,
    #[schema(example = "IM-0042")]
    code: String,
    asker_name: String,
    #[schema(example = "GO 11111")]
    asker_creci: String,
    /// E.164. Only while it is open or released.
    asker_whatsapp: Option<String>,
    is_asker_erased: bool,
    reason: AddressRequestReasonDto,
    status: AddressRequestStatusDto,
    end_cause: Option<AddressRequestEndCauseDto>,
    #[serde(with = "time::serde::rfc3339")]
    asked_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    answered_at: Option<OffsetDateTime>,
    /// The person of the own account. Null when the account has only one.
    answered_by: Option<String>,
    /// The last day that it opens.
    #[schema(format = Date)]
    released_until: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    ended_at: Option<OffsetDateTime>,
    /// The days that the address was opened, as 2026-12-27.
    opened_on: Vec<String>,
    version: i64,
}

impl From<ReceivedRequest> for ReceivedAddressRequestDto {
    fn from(received: ReceivedRequest) -> Self {
        let request = received.request;
        let (property_id, property_title) = received
            .property
            .map(|property| (property.property_id, property.title))
            .unzip();
        Self {
            id: request.id,
            property_id,
            property_title,
            code: code(request.property_code),
            asker_name: request.asker_name,
            asker_creci: request.asker_creci,
            asker_whatsapp: request.asker_whatsapp,
            is_asker_erased: request.asker_workspace_id.is_none(),
            reason: request.reason.into(),
            status: request.status.into(),
            end_cause: request.end_cause.map(Into::into),
            asked_at: request.asked_at,
            expires_at: request.expires_at,
            answered_at: request.answered_at,
            answered_by: received.answered_by,
            released_until: request.released_until.map(|day| day.to_string()),
            ended_at: request.ended_at,
            opened_on: request.opened_on.iter().map(Date::to_string).collect(),
            version: request.version,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReceivedAddressRequestResponse {
    data: ReceivedAddressRequestDto,
}

#[derive(Serialize, ToSchema)]
pub struct ReceivedAddressRequestPageResponse {
    data: Vec<ReceivedAddressRequestDto>,
    meta: PageMeta,
    /// The ones that wait for an answer, whatever the filter.
    waiting: u64,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "As it is in the property now. Only what is filled")]
pub struct ReleasedAddressDto {
    #[schema(format = Date)]
    released_until: String,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    floor: Option<i16>,
    condominium_name: Option<String>,
    zip_code: Option<String>,
    district: String,
    city: String,
    state: String,
}

impl From<Opened> for ReleasedAddressDto {
    fn from(opened: Opened) -> Self {
        let address = opened.address;
        Self {
            released_until: opened.released_until.to_string(),
            street: address.street,
            street_number: address.street_number,
            complement: address.complement,
            block: address.block,
            unit: address.unit,
            floor: address.floor,
            condominium_name: address.condominium_name,
            zip_code: address.zip_code,
            district: address.district,
            city: address.city,
            state: address.state,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReleasedAddressResponse {
    data: ReleasedAddressDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AddressRequestsQuery {
    /// Left out: all of them.
    #[param(inline)]
    situation: Option<AddressRequestSituationDto>,
    #[param(minimum = 1)]
    page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "action_id is made once per form: a repetition answers the first request. No free text"
)]
pub struct AskForCatalogueAddressBody {
    action_id: Uuid,
    reason: AddressRequestReasonDto,
}

#[derive(Deserialize, ToSchema)]
pub struct AddressRequestVersionBody {
    version: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct ReleaseCatalogueAddressBody {
    version: i64,
    /// 7, 15 or 30.
    #[schema(minimum = 7, maximum = 30)]
    days: i16,
    /// The text of the mark that the owner agreed, which the person ticked.
    owner_agreed_version: i16,
}

type SentId = Result<Path<Uuid>, PathRejection>;
type SentQuery = Result<Query<AddressRequestsQuery>, QueryRejection>;
type SentVersion = Result<Json<AddressRequestVersionBody>, JsonRejection>;

/// An id that is not one is of nothing that exists.
fn id_of(id: SentId) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id).map_err(|_| not_found())
}

fn page_of(query: SentQuery) -> Result<(Option<Situation>, PageRequest), UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, None)?;
    Ok((query.situation.map(Into::into), page))
}

fn version_of(id: SentId, body: SentVersion) -> Result<(Uuid, i64), UseCaseError> {
    let id = id_of(id)?;
    let Json(body) = body?;
    Ok((id, body.version))
}

#[utoipa::path(
    post,
    path = "/catalogue/offers/{offer_id}/requests",
    tag = "address request",
    operation_id = "askForCatalogueAddress",
    params(("offer_id" = Uuid, Path)),
    request_body = AskForCatalogueAddressBody,
    responses(
        (status = 201, description = "Asked, or the one that this key made before", body = SentAddressRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The offer is not for this account now", body = ErrorBody),
        (status = 409, description = "conflict: this action_id came before with another reason. refused, with the message to show: it is reserved, it is the own one, there is one already, 5 wait for the same captor, or 7 days did not pass since a refusal", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
        (status = 429, description = "daily_limit_reached: 10 requests in the day of the account", body = ErrorBody),
    )
)]
async fn ask_for_catalogue_address(
    State(requests): State<AddressRequests>,
    actor: Actor,
    offer_id: SentId,
    body: Result<Json<AskForCatalogueAddressBody>, JsonRejection>,
) -> Result<(StatusCode, Json<SentAddressRequestResponse>), UseCaseError> {
    let ask = id_of(offer_id).and_then(|offer_id| {
        let Json(body) = body?;
        Ok(Ask {
            offer_id,
            action_id: body.action_id,
            reason: body.reason.into(),
        })
    });
    let data = requests.ask(&actor, ask).await?.into();
    Ok((
        StatusCode::CREATED,
        Json(SentAddressRequestResponse { data }),
    ))
}

#[utoipa::path(
    get,
    path = "/catalogue/requests/sent",
    tag = "address request",
    operation_id = "listSentAddressRequests",
    params(AddressRequestsQuery),
    responses(
        (status = 200, description = "The ones that the account made, newest first, 20 for each page", body = SentAddressRequestPageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_sent_address_requests(
    State(requests): State<AddressRequests>,
    actor: Actor,
    query: SentQuery,
) -> Result<Json<SentAddressRequestPageResponse>, UseCaseError> {
    let page = requests.list_sent(&actor, page_of(query)).await?;
    Ok(Json(SentAddressRequestPageResponse {
        data: page.items.into_iter().map(Into::into).collect(),
        meta: page.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/catalogue/requests/received",
    tag = "address request",
    operation_id = "listReceivedAddressRequests",
    params(AddressRequestsQuery),
    responses(
        (status = 200, description = "The ones made to the account, newest first, 20 for each page", body = ReceivedAddressRequestPageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_received_address_requests(
    State(requests): State<AddressRequests>,
    actor: Actor,
    query: SentQuery,
) -> Result<Json<ReceivedAddressRequestPageResponse>, UseCaseError> {
    let page = requests.list_received(&actor, page_of(query)).await?;
    Ok(Json(ReceivedAddressRequestPageResponse {
        data: page.items.into_iter().map(Into::into).collect(),
        meta: page.meta,
        waiting: page.waiting,
    }))
}

#[utoipa::path(
    post,
    path = "/catalogue/requests/{id}/withdraw",
    tag = "address request",
    operation_id = "withdrawAddressRequest",
    params(("id" = Uuid, Path)),
    request_body = AddressRequestVersionBody,
    responses(
        (status = 200, description = "Withdrawn by who asked", body = SentAddressRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or did not make this request", body = ErrorBody),
        (status = 409, description = "It was answered or changed meanwhile", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn withdraw_address_request(
    State(requests): State<AddressRequests>,
    actor: Actor,
    id: SentId,
    body: SentVersion,
) -> Result<Json<SentAddressRequestResponse>, UseCaseError> {
    let data = requests
        .withdraw(&actor, version_of(id, body))
        .await?
        .into();
    Ok(Json(SentAddressRequestResponse { data }))
}

#[utoipa::path(
    post,
    path = "/catalogue/requests/{id}/release",
    tag = "address request",
    operation_id = "releaseCatalogueAddress",
    params(("id" = Uuid, Path)),
    request_body = ReleaseCatalogueAddressBody,
    responses(
        (status = 200, description = "Released by the captor", body = ReceivedAddressRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or is not the captor of this request", body = ErrorBody),
        (status = 409, description = "conflict: it ended or changed meanwhile. refused, with the message to show: the asker does not take part now", body = ErrorBody),
        (status = 422, description = "Another number of days, or without the mark that the owner agreed", body = ErrorBody),
    )
)]
async fn release_catalogue_address(
    State(requests): State<AddressRequests>,
    actor: Actor,
    id: SentId,
    body: Result<Json<ReleaseCatalogueAddressBody>, JsonRejection>,
) -> Result<Json<ReceivedAddressRequestResponse>, UseCaseError> {
    let sent = id_of(id).and_then(|id| {
        let Json(body) = body?;
        let release = Release {
            version: body.version,
            days: body.days,
            owner_agreed_version: body.owner_agreed_version,
        };
        Ok((id, release))
    });
    let data = requests.release(&actor, sent).await?.into();
    Ok(Json(ReceivedAddressRequestResponse { data }))
}

#[utoipa::path(
    post,
    path = "/catalogue/requests/{id}/refuse",
    tag = "address request",
    operation_id = "refuseAddressRequest",
    params(("id" = Uuid, Path)),
    request_body = AddressRequestVersionBody,
    responses(
        (status = 200, description = "Not released. The asker does not read why", body = ReceivedAddressRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or is not the captor of this request", body = ErrorBody),
        (status = 409, description = "It ended or changed meanwhile", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn refuse_address_request(
    State(requests): State<AddressRequests>,
    actor: Actor,
    id: SentId,
    body: SentVersion,
) -> Result<Json<ReceivedAddressRequestResponse>, UseCaseError> {
    let data = requests.refuse(&actor, version_of(id, body)).await?.into();
    Ok(Json(ReceivedAddressRequestResponse { data }))
}

#[utoipa::path(
    post,
    path = "/catalogue/requests/{id}/end",
    tag = "address request",
    operation_id = "endAddressAccess",
    params(("id" = Uuid, Path)),
    request_body = AddressRequestVersionBody,
    responses(
        (status = 200, description = "The address stops opening now", body = ReceivedAddressRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or is not the captor of this request", body = ErrorBody),
        (status = 409, description = "It ended or changed meanwhile", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn end_address_access(
    State(requests): State<AddressRequests>,
    actor: Actor,
    id: SentId,
    body: SentVersion,
) -> Result<Json<ReceivedAddressRequestResponse>, UseCaseError> {
    let data = requests.end(&actor, version_of(id, body)).await?.into();
    Ok(Json(ReceivedAddressRequestResponse { data }))
}

#[utoipa::path(
    post,
    path = "/catalogue/requests/{id}/address",
    tag = "address request",
    operation_id = "openReleasedAddress",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The address, with the day recorded for both sides", body = ReleasedAddressResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "It is not released to this account now. It does not say why", body = ErrorBody),
    )
)]
async fn open_released_address(
    State(requests): State<AddressRequests>,
    actor: Actor,
    id: SentId,
) -> Result<Json<ReleasedAddressResponse>, UseCaseError> {
    let data = requests.open(&actor, id_of(id)).await?.into();
    Ok(Json(ReleasedAddressResponse { data }))
}
