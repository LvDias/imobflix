use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::people::CatalogueBrokerDto;
use super::{closed, closed_to};
use crate::context::CatalogueContext;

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

pub fn router(_context: &CatalogueContext) -> Router {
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
    /// Null: the captor does not take part now.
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
        (status = 409, description = "refused, with the message to show: it is reserved, it is the own one, there is one already, 5 wait for the same captor, or 7 days did not pass since a refusal", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
        (status = 429, description = "daily_limit_reached: 10 requests in the day of the account", body = ErrorBody),
    )
)]
async fn ask_for_catalogue_address(
    actor: Actor,
) -> Result<(StatusCode, Json<SentAddressRequestResponse>), UseCaseError> {
    closed_to(&actor)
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
    _actor: Actor,
) -> Result<Json<SentAddressRequestPageResponse>, UseCaseError> {
    closed()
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
    _actor: Actor,
) -> Result<Json<ReceivedAddressRequestPageResponse>, UseCaseError> {
    closed()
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
    actor: Actor,
) -> Result<Json<SentAddressRequestResponse>, UseCaseError> {
    closed_to(&actor)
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
        (status = 409, description = "It ended or changed meanwhile", body = ErrorBody),
        (status = 422, description = "Another number of days, or without the mark that the owner agreed", body = ErrorBody),
    )
)]
async fn release_catalogue_address(
    actor: Actor,
) -> Result<Json<ReceivedAddressRequestResponse>, UseCaseError> {
    closed_to(&actor)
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
    actor: Actor,
) -> Result<Json<ReceivedAddressRequestResponse>, UseCaseError> {
    closed_to(&actor)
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
    actor: Actor,
) -> Result<Json<ReceivedAddressRequestResponse>, UseCaseError> {
    closed_to(&actor)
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
    actor: Actor,
) -> Result<Json<ReleasedAddressResponse>, UseCaseError> {
    closed_to(&actor)
}
