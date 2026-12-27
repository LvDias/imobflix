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
    AnswerCustomerRequestBody, AnsweredCustomerRequestResponse, CustomerRequestListResponse,
    FoundCustomerListResponse, RecordCustomerRequestBody, SearchDepartedCustomerBody,
};
use crate::application::repositories::traits::{CustomerRequestKey, ShownToErase};
use crate::application::usecases::departure::request::{
    AnswerCustomerRequest, CustomerRequestUseCase, RecordCustomerRequest,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresDepartureRequestRepository;

#[derive(OpenApi)]
#[openapi(paths(
    search_departed_customers,
    record_customer_request,
    list_customer_requests,
    answer_customer_request
))]
pub struct ApiDoc;

type Requests = Arc<CustomerRequestUseCase>;

pub fn router(context: &CustomersContext) -> Router {
    Router::new()
        .route("/member-departures/search", post(search_departed_customers))
        .route(
            "/member-departures/{id}/customers/{contact_id}/requests",
            post(record_customer_request),
        )
        .route("/departures/{id}/requests", get(list_customer_requests))
        .route(
            "/departures/{id}/requests/{request_id}/answer",
            post(answer_customer_request),
        )
        .with_state(Arc::new(CustomerRequestUseCase {
            requests: Arc::new(PostgresDepartureRequestRepository::new(
                context.pool.clone(),
                context.encryption.clone(),
                context.properties.clone(),
            )),
            members: context.members.clone(),
            limits: context.limits.clone(),
            passwords: context.passwords.clone(),
            storage: context.storage.clone(),
        }))
}

#[utoipa::path(
    post,
    path = "/member-departures/search",
    tag = "departure",
    operation_id = "searchDepartedCustomers",
    request_body = SearchDepartedCustomerBody,
    responses(
        (status = 200, description = "The customers with this number who left with a broker, and never whether they arrived anywhere. Recorded in the audit. Who asked to be erased is not found again. By WhatsApp the name has to match too (the same first name, and every word of the shorter one in the longer): another name, two records of the same broker and nobody are the same empty list", body = FoundCustomerListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency, on the web channel", body = ErrorBody),
        (status = 422, description = "Field number: only a part of it. Field name: missing, and the number may be a WhatsApp", body = ErrorBody),
        (status = 429, description = "More than 30 searches in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn search_departed_customers(
    State(requests): State<Requests>,
    actor: Actor,
    body: Result<Json<SearchDepartedCustomerBody>, JsonRejection>,
) -> Result<Json<FoundCustomerListResponse>, UseCaseError> {
    let Json(body) = body?;
    let found = requests.search(&actor, &body.number, body.name).await?;
    Ok(Json(found.into()))
}

#[utoipa::path(
    post,
    path = "/member-departures/{id}/customers/{contact_id}/requests",
    tag = "departure",
    operation_id = "recordCustomerRequest",
    params(("id" = Uuid, Path), ("contact_id" = Uuid, Path)),
    request_body = RecordCustomerRequestBody,
    responses(
        (status = 204, description = "Recorded, and who left is told. Of several corrections of a customer, at most one e-mail a day. The answer is the same whether the customer arrived or waits, and whether the copy of the agency is erased now or later"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency, on the web channel", body = ErrorBody),
        (status = 404, description = "Not a customer who left in this departure, or one who already asked to be erased", body = ErrorBody),
        (status = 409, description = "conflict: the properties, authorizations, files of a rental, units or reservations that would leave are not all in the lists; nothing was recorded, and the page reads getErasureItems again", body = ErrorBody),
        (status = 422, description = "Field note or current_password", body = ErrorBody),
        (status = 429, description = "Too many wrong passwords, or more than 30 requests in a day, with Retry-After", body = ErrorBody),
    )
)]
async fn record_customer_request(
    State(requests): State<Requests>,
    actor: Actor,
    client_ip: ClientIp,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<RecordCustomerRequestBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Path((departure_id, contact_id)) = ids.map_err(|_| UseCaseError::NotFound("contact"))?;
    let Json(body) = body?;
    let request = RecordCustomerRequest {
        departure_id,
        contact_id,
        kind: body.kind.into(),
        note: body.note,
        shown: ShownToErase {
            property_ids: body.erased_property_ids,
            authorization_ids: body.erased_authorization_ids,
            rental_file_ids: body.erased_rental_file_ids,
            unit_ids: body.leaving_unit_ids,
            reservation_ids: body.leaving_reservation_ids,
        },
        current_password: body.current_password,
        ip_subject: client_ip.limit_subject(),
    };
    requests.record(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/departures/{id}/requests",
    tag = "departure",
    operation_id = "listCustomerRequests",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What the customers who left with this person asked the agency for, the ones with a term first and the answered ones last. At most 500. answer_until is the real last day: it is later than 10 days when the e-mail went out late", body = CustomerRequestListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person", body = ErrorBody),
    )
)]
async fn list_customer_requests(
    State(requests): State<Requests>,
    user: SignedInUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CustomerRequestListResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("departure"))?;
    let listed = requests.list(user.user_id, id).await?;
    Ok(Json(listed.into()))
}

#[utoipa::path(
    post,
    path = "/departures/{id}/requests/{request_id}/answer",
    tag = "departure",
    operation_id = "answerCustomerRequest",
    params(("id" = Uuid, Path), ("request_id" = Uuid, Path)),
    request_body = AnswerCustomerRequestBody,
    responses(
        (status = 200, description = "Recorded, once. The agency is told only of a contest about a held customer. done erases what waits for this person when the request is to erase, also from the properties that wait, now, on kept_until, or later with waits_for_rental; it cannot be undone", body = AnsweredCustomerRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person, or not a request of it", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: already answered, done for a customer who is already in the account of this person, or it is late to contest. conflict: the written request, or the customer in the account of this person, arrived after the page was read", body = ErrorBody),
        (status = 422, description = "Field answer, reason or current_password", body = ErrorBody),
        (status = 429, description = "Too many wrong passwords", body = ErrorBody),
    )
)]
async fn answer_customer_request(
    State(requests): State<Requests>,
    user: SignedInUser,
    client_ip: ClientIp,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<AnswerCustomerRequestBody>, JsonRejection>,
) -> Result<Json<AnsweredCustomerRequestResponse>, UseCaseError> {
    let not_found = |_| UseCaseError::NotFound("customer request");
    let Path((departure_id, request_id)) = ids.map_err(not_found)?;
    let Json(body) = body?;
    let (reply, current_password) = body.into_parts();
    let request = AnswerCustomerRequest {
        user_id: user.user_id,
        key: CustomerRequestKey {
            departure_id,
            request_id,
        },
        reply,
        current_password,
        ip_subject: client_ip.limit_subject(),
    };
    Ok(Json(requests.answer(request).await?.into()))
}
