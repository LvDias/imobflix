mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ClientIp, ErrorBody, SignedInUser, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AnswerBrokerRequestBody, BrokerRequestListResponse, ErasureToConfirmListResponse,
    KnownCustomerListResponse, RecordBrokerRequestBody, SearchKnownCustomerBody,
};
use crate::application::repositories::traits::{NewBrokerRequest, OwnDeparture};
use crate::application::usecases::departure::broker_request::{
    AnswerBrokerRequest, BrokerRequestUseCase,
};
use crate::context::CustomersContext;
use crate::infra::jobs::broker_requests;

#[derive(OpenApi)]
#[openapi(paths(
    search_known_customers,
    record_broker_request,
    list_broker_requests,
    list_erasures_to_confirm,
    answer_broker_request
))]
pub struct ApiDoc;

type Requests = Arc<BrokerRequestUseCase>;

pub fn router(context: &CustomersContext) -> Router {
    Router::new()
        .route(
            "/departures/{id}/customers/search",
            post(search_known_customers),
        )
        .route(
            "/departures/{id}/customers/{contact_id}/requests",
            post(record_broker_request),
        )
        .route("/broker-requests", get(list_broker_requests))
        .route(
            "/member-departures/erasures-to-confirm",
            get(list_erasures_to_confirm),
        )
        .route("/broker-requests/{id}/answer", post(answer_broker_request))
        .with_state(Arc::new(broker_requests(context)))
}

#[utoipa::path(
    post,
    path = "/departures/{id}/customers/search",
    tag = "departure",
    operation_id = "searchKnownCustomers",
    params(("id" = Uuid, Path)),
    request_body = SearchKnownCustomerBody,
    responses(
        (status = 200, description = "The customers this person brought to the agency they left, by a number they filled in. A number the agency wrote later finds nobody. Empty is the same for who was never theirs and who is not there any more. It never says whether the customer went, stayed or was removed. The agency does not learn of the search", body = KnownCustomerListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person", body = ErrorBody),
        (status = 422, description = "Field number: only a part of it", body = ErrorBody),
        (status = 429, description = "More than 30 searches in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn search_known_customers(
    State(requests): State<Requests>,
    user: SignedInUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SearchKnownCustomerBody>, JsonRejection>,
) -> Result<Json<KnownCustomerListResponse>, UseCaseError> {
    let Path(departure_id) = id.map_err(|_| UseCaseError::NotFound("departure"))?;
    let Json(body) = body?;
    let from = OwnDeparture {
        departure_id,
        user_id: user.user_id,
    };
    let found = requests.search(from, &body.number).await?;
    Ok(Json(found.into()))
}

#[utoipa::path(
    post,
    path = "/departures/{id}/customers/{contact_id}/requests",
    tag = "departure",
    operation_id = "recordBrokerRequest",
    params(("id" = Uuid, Path), ("contact_id" = Uuid, Path)),
    request_body = RecordBrokerRequestBody,
    responses(
        (status = 204, description = "Sent to owner and admin of the agency, who decide. The answer is the same when it is repeated, and it says nothing of where the customer is"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person, or not a customer of theirs in it", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: this page already asks them about erasing this customer", body = ErrorBody),
        (status = 422, description = "Field note", body = ErrorBody),
        (status = 429, description = "More than 30 requests in a day, with Retry-After", body = ErrorBody),
    )
)]
async fn record_broker_request(
    State(requests): State<Requests>,
    user: SignedInUser,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<RecordBrokerRequestBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Path((departure_id, contact_id)) = ids.map_err(|_| UseCaseError::NotFound("contact"))?;
    let Json(body) = body?;
    let new = NewBrokerRequest {
        from: OwnDeparture {
            departure_id,
            user_id: user.user_id,
        },
        contact_id,
        kind: body.kind.into(),
        note: body.note,
    };
    requests.record(new).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/broker-requests",
    tag = "departure",
    operation_id = "listBrokerRequests",
    responses(
        (status = 200, description = "What people who left recorded that a customer asked for, still without an answer, the oldest first. At most 500", body = BrokerRequestListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency, on the web channel", body = ErrorBody),
    )
)]
async fn list_broker_requests(
    State(requests): State<Requests>,
    actor: Actor,
) -> Result<Json<BrokerRequestListResponse>, UseCaseError> {
    Ok(Json(requests.list(&actor).await?.into()))
}

#[utoipa::path(
    get,
    path = "/member-departures/erasures-to-confirm",
    tag = "departure",
    operation_id = "listErasuresToConfirm",
    responses(
        (status = 200, description = "Customers who left, asked to be erased, and wait. data: more would leave of the properties than was confirmed. waits_for_property_copy: the copy of a property that left with the broker is not made yet, and there is nothing to do. The first to leave first, at most 500 of each. A request from before the departure is in listErasureRequests instead, and one that the broker passed on in listBrokerRequests", body = ErasureToConfirmListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency, on the web channel", body = ErrorBody),
    )
)]
async fn list_erasures_to_confirm(
    State(requests): State<Requests>,
    actor: Actor,
) -> Result<Json<ErasureToConfirmListResponse>, UseCaseError> {
    Ok(Json(requests.list_waiting(&actor).await?.into()))
}

#[utoipa::path(
    post,
    path = "/broker-requests/{id}/answer",
    tag = "departure",
    operation_id = "answerBrokerRequest",
    params(("id" = Uuid, Path)),
    request_body = AnswerBrokerRequestBody,
    responses(
        (status = 204, description = "Recorded, once. done to an erasure cannot be undone: of who left it erases only what the agency has, with their properties and authorizations, also after the term erased its copy (is_copy_erased), now or as soon as the package is checked and no closed deal keeps it; of who is held it erases everything, in the next run of the routine, without a term to contest"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency, on the web channel", body = ErrorBody),
        (status = 404, description = "Not a request of this account", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: already answered, or a removed customer without an open request of the agency, erased in the list of the removed ones. conflict: the hold started or ended since the page was read (saw_held), or the properties, authorizations or files of a rental that would leave are not all in the lists; nothing was erased nor answered, and the page reads both again, with getErasureItems", body = ErrorBody),
        (status = 422, description = "Field answer, reason, current_password or saw_held", body = ErrorBody),
        (status = 429, description = "Too many wrong passwords", body = ErrorBody),
    )
)]
async fn answer_broker_request(
    State(requests): State<Requests>,
    actor: Actor,
    client_ip: ClientIp,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AnswerBrokerRequestBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("customer request"))?;
    let Json(body) = body?;
    let (answer, current_password) = body.into_parts();
    let request = AnswerBrokerRequest {
        id,
        answer,
        current_password,
        ip_subject: client_ip.limit_subject(),
    };
    requests.answer(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}
