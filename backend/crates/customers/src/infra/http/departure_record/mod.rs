mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, SignedInUser, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AnswerCommissionBody, AnswerContestBody, ContestSettlementBody, ListDeparturesQuery,
    MemberDepartureListResponse, MemberDepartureResponse, MyDepartureListResponse,
    MyDepartureResponse, RecordCommissionBody,
};
use crate::application::repositories::traits::SettlementKey;
use crate::application::usecases::departure::record::DepartureRecordUseCase;
use crate::context::CustomersContext;
use crate::infra::database::PostgresDepartureRecordRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_my_departures,
    get_my_departure,
    answer_commission,
    contest_settlement,
    list_member_departures,
    get_member_departure,
    record_commission,
    answer_contest
))]
pub struct ApiDoc;

type Records = Arc<DepartureRecordUseCase>;

pub fn router(context: &CustomersContext) -> Router {
    Router::new()
        .route("/departures", get(list_my_departures))
        .route("/departures/{id}", get(get_my_departure))
        .route(
            "/departures/{id}/deals/{deal_id}/commission-answer",
            post(answer_commission),
        )
        .route(
            "/departures/{id}/deals/{deal_id}/contest",
            post(contest_settlement),
        )
        .route("/member-departures", get(list_member_departures))
        .route("/member-departures/{id}", get(get_member_departure))
        .route(
            "/member-departures/{id}/deals/{deal_id}/commission",
            post(record_commission),
        )
        .route(
            "/member-departures/{id}/deals/{deal_id}/contest-answer",
            post(answer_contest),
        )
        .with_state(Arc::new(DepartureRecordUseCase {
            records: Arc::new(PostgresDepartureRecordRepository::new(
                context.pool.clone(),
                context.properties.clone(),
            )),
            members: context.members.clone(),
            waits: context.departures.has_waiting_term(),
            is_delivery_paused: context.departures.is_delivery_paused(),
        }))
}

fn departure_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("departure"))
}

fn settlement(
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<SettlementKey, UseCaseError> {
    let Path((departure_id, deal_id)) = ids.map_err(|_| UseCaseError::NotFound("departure"))?;
    Ok(SettlementKey {
        departure_id,
        deal_id,
    })
}

#[utoipa::path(
    get,
    path = "/departures",
    tag = "departure",
    operation_id = "listMyDepartures",
    params(ListDeparturesQuery),
    responses(
        (status = 200, description = "The agencies this person left, newest first, in whatever account they are now, or in none", body = MyDepartureListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_my_departures(
    State(records): State<Records>,
    user: SignedInUser,
    query: Result<Query<ListDeparturesQuery>, QueryRejection>,
) -> Result<Json<MyDepartureListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = records.list_mine(user.user_id, page).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/departures/{id}",
    tag = "departure",
    operation_id = "getMyDeparture",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What is still between this person and the agency they left", body = MyDepartureResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person", body = ErrorBody),
    )
)]
async fn get_my_departure(
    State(records): State<Records>,
    user: SignedInUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<MyDepartureResponse>, UseCaseError> {
    let response = records.get_mine(user.user_id, departure_id(id)?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/departures/{id}/deals/{deal_id}/commission-answer",
    tag = "departure",
    operation_id = "answerCommission",
    params(("id" = Uuid, Path), ("deal_id" = Uuid, Path)),
    request_body = AnswerCommissionBody,
    responses(
        (status = 204, description = "Recorded. It moves no money and changes no term"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person, or not a deal of it", body = ErrorBody),
        (status = 409, description = "refused: already answered, or the agency recorded another one", body = ErrorBody),
        (status = 422, description = "Invalid data", body = ErrorBody),
    )
)]
async fn answer_commission(
    State(records): State<Records>,
    user: SignedInUser,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<AnswerCommissionBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let key = settlement(ids)?;
    let Json(body) = body?;
    let answer = body.answer.into();
    records
        .answer_commission(user.user_id, key, body.commission_id, answer)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/departures/{id}/deals/{deal_id}/contest",
    tag = "departure",
    operation_id = "contestSettlement",
    params(("id" = Uuid, Path), ("deal_id" = Uuid, Path)),
    request_body = ContestSettlementBody,
    responses(
        (status = 204, description = "Recorded, once per deal. The term of a hold does not change"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Not a departure of this person, or not a deal of it", body = ErrorBody),
        (status = 409, description = "refused: already contested, the hold ended, or nothing to contest", body = ErrorBody),
        (status = 422, description = "Invalid data", body = ErrorBody),
    )
)]
async fn contest_settlement(
    State(records): State<Records>,
    user: SignedInUser,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<ContestSettlementBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let key = settlement(ids)?;
    let Json(body) = body?;
    let (reason, asked) = body.into_parts()?;
    records.contest(user.user_id, key, reason, asked).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/member-departures",
    tag = "departure",
    operation_id = "listMemberDepartures",
    params(ListDeparturesQuery),
    responses(
        (status = 200, description = "Who left this agency: the ones with deals_to_answer first, and then the newest", body = MemberDepartureListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_member_departures(
    State(records): State<Records>,
    actor: Actor,
    query: Result<Query<ListDeparturesQuery>, QueryRejection>,
) -> Result<Json<MemberDepartureListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = records.list_of_agency(&actor, page).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/member-departures/{id}",
    tag = "departure",
    operation_id = "getMemberDeparture",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What is still between the agency and who left it", body = MemberDepartureResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency", body = ErrorBody),
        (status = 404, description = "Not a departure of this agency", body = ErrorBody),
    )
)]
async fn get_member_departure(
    State(records): State<Records>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<MemberDepartureResponse>, UseCaseError> {
    let response = records.get_of_agency(&actor, departure_id(id)?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/member-departures/{id}/deals/{deal_id}/commission",
    tag = "departure",
    operation_id = "recordCommission",
    params(("id" = Uuid, Path), ("deal_id" = Uuid, Path)),
    request_body = RecordCommissionBody,
    responses(
        (status = 204, description = "Recorded in place of the one before, and the person is asked again. It moves no money"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency", body = ErrorBody),
        (status = 404, description = "Not a departure of this agency, or not a deal of it", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: the person accepted one, someone recorded another since the page was read, or the deal takes none", body = ErrorBody),
        (status = 422, description = "Invalid data", body = ErrorBody),
    )
)]
async fn record_commission(
    State(records): State<Records>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<RecordCommissionBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let key = settlement(ids)?;
    let Json(body) = body?;
    let (value, replaces) = body.into_parts()?;
    records
        .record_commission(&actor, key, value, replaces)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/member-departures/{id}/deals/{deal_id}/contest-answer",
    tag = "departure",
    operation_id = "answerContest",
    params(("id" = Uuid, Path), ("deal_id" = Uuid, Path)),
    request_body = AnswerContestBody,
    responses(
        (status = 204, description = "Recorded, once"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only owner and admin of an agency", body = ErrorBody),
        (status = 404, description = "Not a departure of this agency, or not a deal of it", body = ErrorBody),
        (status = 409, description = "refused: no contest waits for an answer, or the hold ended", body = ErrorBody),
        (status = 422, description = "An answer of the other kind of contest", body = ErrorBody),
    )
)]
async fn answer_contest(
    State(records): State<Records>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<AnswerContestBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let key = settlement(ids)?;
    let Json(body) = body?;
    records
        .answer_contest(&actor, key, body.answer.into())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
