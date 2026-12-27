pub mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

pub use self::dto::DealLinkDto;
use self::dto::{
    ActivityResponse, AnswerProposalBody, RegisterActivityBody, TimelineQuery, TimelineResponse,
    UpdateActivityBody,
};
use crate::application::usecases::activity::answer::AnswerProposalUseCase;
use crate::application::usecases::activity::list_timeline::ListTimelineUseCase;
use crate::application::usecases::activity::register::RegisterActivityUseCase;
use crate::application::usecases::activity::remove::{
    RemoveActivityRequest, RemoveActivityUseCase,
};
use crate::application::usecases::activity::update::UpdateActivityUseCase;
use crate::context::CustomersContext;
use crate::enterprise::entities::{Activity, ActivityTarget};
use crate::infra::database::PostgresActivityRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_contact_timeline,
    list_deal_timeline,
    register_activity,
    update_activity,
    remove_activity,
    answer_proposal
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ActivityState {
    list_timeline: Arc<ListTimelineUseCase>,
    register: Arc<RegisterActivityUseCase>,
    update: Arc<UpdateActivityUseCase>,
    remove: Arc<RemoveActivityUseCase>,
    answer: Arc<AnswerProposalUseCase>,
    proposals_enabled: bool,
}

impl ActivityState {
    fn require_proposals(&self, field: &str, is_asked: bool) -> Result<(), UseCaseError> {
        if is_asked && !self.proposals_enabled {
            return Err(UseCaseError::validation(
                field,
                "As propostas com situação não estão disponíveis agora.",
            ));
        }
        Ok(())
    }

    fn show(&self, activity: Activity) -> Result<Json<ActivityResponse>, UseCaseError> {
        Ok(Json(ActivityResponse::new(
            activity,
            self.proposals_enabled,
        )?))
    }
}

pub fn router(context: &CustomersContext) -> Router {
    let activities = Arc::new(PostgresActivityRepository::new(context.pool.clone()));
    let state = ActivityState {
        list_timeline: Arc::new(ListTimelineUseCase::new(
            activities.clone(),
            context.members.clone(),
        )),
        register: Arc::new(RegisterActivityUseCase::new(activities.clone())),
        update: Arc::new(UpdateActivityUseCase::new(activities.clone())),
        remove: Arc::new(RemoveActivityUseCase::new(activities.clone())),
        answer: Arc::new(AnswerProposalUseCase::new(activities)),
        proposals_enabled: context.proposals_enabled,
    };
    Router::new()
        .route("/contacts/{id}/timeline", get(list_contact_timeline))
        .route("/deals/{id}/timeline", get(list_deal_timeline))
        .route("/activities", post(register_activity))
        .route(
            "/activities/{id}",
            put(update_activity).delete(remove_activity),
        )
        .route("/activities/{id}/answer", post(answer_proposal))
        .with_state(state)
}

async fn timeline(
    state: ActivityState,
    actor: Actor,
    target: ActivityTarget,
    query: Result<Query<TimelineQuery>, QueryRejection>,
) -> Result<Json<TimelineResponse>, UseCaseError> {
    let Query(query) = query?;
    state.require_proposals("type", query.asks_for_proposals())?;
    let response = state
        .list_timeline
        .handle(&actor, query.about(target)?)
        .await?;
    Ok(Json(TimelineResponse::new(
        response.data,
        response.meta,
        state.proposals_enabled,
    )))
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/timeline",
    tag = "activity",
    operation_id = "listContactTimeline",
    params(("id" = Uuid, Path), TimelineQuery),
    responses(
        (status = 200, description = "What happened to the contact and to its deals, newest first", body = TimelineResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Contact not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_contact_timeline(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TimelineQuery>, QueryRejection>,
) -> Result<Json<TimelineResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("contact"))?;
    timeline(state, actor, ActivityTarget::Contact(id), query).await
}

#[utoipa::path(
    get,
    path = "/deals/{id}/timeline",
    tag = "activity",
    operation_id = "listDealTimeline",
    params(("id" = Uuid, Path), TimelineQuery),
    responses(
        (status = 200, description = "Comments, records and history of the deal, newest first", body = TimelineResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_deal_timeline(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TimelineQuery>, QueryRejection>,
) -> Result<Json<TimelineResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("deal"))?;
    timeline(state, actor, ActivityTarget::Deal(id), query).await
}

#[utoipa::path(
    post,
    path = "/activities",
    tag = "activity",
    operation_id = "registerActivity",
    request_body = RegisterActivityBody,
    responses(
        (status = 201, description = "Registered, now or by an earlier request with the same action_id, with the caller as author", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The record of this action_id was removed, came from somebody else, or is about a contact or deal the person no longer sees", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: everybody in the deal was anonymized, or the proposal of answers already has an answer; conflict: that proposal changed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid contact_id, deal_id, kind, occurred_at, text, amount_cents, valid_until or proposal", body = ErrorBody),
    )
)]
async fn register_activity(
    State(state): State<ActivityState>,
    actor: Actor,
    body: Result<Json<RegisterActivityBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ActivityResponse>), UseCaseError> {
    let Json(body) = body?;
    state.require_proposals("proposal", body.has_proposal())?;
    let response = state.register.handle(&actor, body.try_into()?).await?;
    Ok((StatusCode::CREATED, state.show(response.data)?))
}

#[utoipa::path(
    put,
    path = "/activities/{id}",
    tag = "activity",
    operation_id = "updateActivity",
    params(("id" = Uuid, Path)),
    request_body = UpdateActivityBody,
    responses(
        (status = 200, description = "Saved; the author and the contact or deal stay", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or neither the author, the owner nor an admin", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or an entry written by the system", body = ErrorBody),
        (status = 409, description = "conflict: changed by someone else, or erased, meanwhile; refused, with the message to show: a proposal that has an answer, or that would stop being one", body = ErrorBody),
        (status = 422, description = "Invalid kind, occurred_at, text, amount_cents, valid_until or proposal", body = ErrorBody),
    )
)]
async fn update_activity(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateActivityBody>, JsonRejection>,
) -> Result<Json<ActivityResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("activity"))?;
    let Json(body) = body?;
    state.require_proposals("proposal", body.has_proposal())?;
    let response = state.update.handle(&actor, body.into_request(id)).await?;
    state.show(response.data)
}

#[utoipa::path(
    delete,
    path = "/activities/{id}",
    tag = "activity",
    operation_id = "removeActivity",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or neither the author, the owner nor an admin", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or an entry written by the system", body = ErrorBody),
        (status = 409, description = "Only of a proposal with a state. refused, with the message to show: it has an answer; conflict: it changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_activity(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ActivityResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("activity"))?;
    let response = state
        .remove
        .handle(&actor, RemoveActivityRequest { id })
        .await?;
    state.show(response.data)
}

#[utoipa::path(
    post,
    path = "/activities/{id}/answer",
    tag = "activity",
    operation_id = "answerProposal",
    description = "What happened to a proposal with a state, by anyone who may write in the deal, also when it has expired. A counter-offer is another proposal: registerActivity, with proposal.answers. The deal does not change",
    params(("id" = Uuid, Path)),
    request_body = AnswerProposalBody,
    responses(
        (status = 200, description = "Saved, now or by an earlier request with the same action_id; the history of the deal has the answer", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not a proposal with a state in this workspace, or in a deal the person does not see", body = ErrorBody),
        (status = 409, description = "conflict: it changed meanwhile; refused, with the message to show: it already has an answer, the deal already has an accepted one, its counter-offer is still there, or everybody in the deal was anonymized", body = ErrorBody),
        (status = 422, description = "Invalid action_id, version or status, or proposals are turned off", body = ErrorBody),
    )
)]
async fn answer_proposal(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AnswerProposalBody>, JsonRejection>,
) -> Result<Json<ActivityResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("activity"))?;
    let Json(body) = body?;
    state.require_proposals("status", true)?;
    let response = state.answer.handle(&actor, body.into_request(id)).await?;
    state.show(response.data)
}
