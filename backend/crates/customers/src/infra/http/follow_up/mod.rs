mod dto;
#[cfg(test)]
mod tests;

use std::slice;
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
    CompleteFollowUpBody, FollowUpBody, FollowUpListResponse, FollowUpResponse, ListFollowUpsQuery,
    ListPropertyVisitsQuery, PropertyVisitListResponse, RegisterFollowUpBody,
};
use crate::application::ports::PropertyDirectory;
use crate::application::usecases::follow_up::complete::CompleteFollowUpUseCase;
use crate::application::usecases::follow_up::list::ListFollowUpsUseCase;
use crate::application::usecases::follow_up::list_of_property::{
    ListPropertyVisitsRequest, ListPropertyVisitsUseCase,
};
use crate::application::usecases::follow_up::register::{
    RegisterFollowUpRequest, RegisterFollowUpUseCase,
};
use crate::application::usecases::follow_up::remove::{
    RemoveFollowUpRequest, RemoveFollowUpUseCase,
};
use crate::application::usecases::follow_up::update::{
    UpdateFollowUpRequest, UpdateFollowUpUseCase,
};
use crate::application::usecases::follow_up::{FollowUpFields, FollowUpView, show_visits};
use crate::context::CustomersContext;
use crate::infra::database::PostgresFollowUpRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_follow_ups,
    register_follow_up,
    update_follow_up,
    complete_follow_up,
    remove_follow_up,
    list_property_visits
))]
pub struct ApiDoc;

#[derive(Clone)]
struct FollowUpState {
    list: Arc<ListFollowUpsUseCase>,
    register: Arc<RegisterFollowUpUseCase>,
    update: Arc<UpdateFollowUpUseCase>,
    complete: Arc<CompleteFollowUpUseCase>,
    remove: Arc<RemoveFollowUpUseCase>,
    properties: Arc<dyn PropertyDirectory>,
    visits_enabled: bool,
}

impl FollowUpState {
    async fn answer(
        &self,
        actor: &Actor,
        mut view: FollowUpView,
    ) -> Result<Json<FollowUpResponse>, UseCaseError> {
        show_visits(&*self.properties, actor, slice::from_mut(&mut view)).await?;
        Ok(Json(view.into()))
    }
}

pub fn router(context: &CustomersContext) -> Router {
    let follow_ups = Arc::new(PostgresFollowUpRepository::new(context.pool.clone()));
    let members = &context.members;
    let of_property = Arc::new(ListPropertyVisitsUseCase::new(
        follow_ups.clone(),
        members.clone(),
        context.property_directory.clone(),
    ));
    let state = FollowUpState {
        list: Arc::new(ListFollowUpsUseCase::new(
            follow_ups.clone(),
            members.clone(),
        )),
        register: Arc::new(RegisterFollowUpUseCase::new(
            follow_ups.clone(),
            members.clone(),
            context.property_directory.clone(),
        )),
        update: Arc::new(UpdateFollowUpUseCase::new(
            follow_ups.clone(),
            members.clone(),
            context.property_directory.clone(),
        )),
        complete: Arc::new(CompleteFollowUpUseCase::new(
            follow_ups.clone(),
            members.clone(),
        )),
        remove: Arc::new(RemoveFollowUpUseCase::new(follow_ups, members.clone())),
        properties: context.property_directory.clone(),
        visits_enabled: context.visits_enabled,
    };
    let router = Router::new()
        .route("/follow-ups", get(list_follow_ups).post(register_follow_up))
        .route(
            "/follow-ups/{id}",
            put(update_follow_up).delete(remove_follow_up),
        )
        .route("/follow-ups/{id}/complete", post(complete_follow_up))
        .with_state(state);
    if !context.property_visits_enabled {
        return router;
    }
    router.merge(
        Router::new()
            .route("/properties/{id}/visits", get(list_property_visits))
            .with_state(of_property),
    )
}

fn follow_up_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("follow_up"))
}

#[utoipa::path(
    get,
    path = "/follow-ups",
    tag = "follow_up",
    operation_id = "listFollowUps",
    description = "Open follow-ups, the earliest first and, on the same day, those with a time first. assignee is a member id, me, or nobody for those left by who is no longer in the workspace (owner and admin only); without it, everyone's. when=late is of days before today, in São Paulo; when=today is the whole day, also what its time has passed; when=until_today is both, late first. With from and to, both or none and at most 42 days, only those of these days, and the completed ones too",
    params(ListFollowUpsQuery),
    responses(
        (status = 200, description = "OK", body = FollowUpListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or assignee=nobody without customer:manage", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_follow_ups(
    State(state): State<FollowUpState>,
    actor: Actor,
    query: Result<Query<ListFollowUpsQuery>, QueryRejection>,
) -> Result<Json<FollowUpListResponse>, UseCaseError> {
    let Query(query) = query?;
    let mut response = state.list.handle(&actor, query.try_into()?).await?;
    show_visits(&*state.properties, &actor, &mut response.data).await?;
    Ok(Json(FollowUpListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    post,
    path = "/follow-ups",
    tag = "follow_up",
    operation_id = "registerFollowUp",
    request_body = RegisterFollowUpBody,
    responses(
        (status = 201, description = "Registered, now or by an earlier request with the same action_id", body = FollowUpResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The follow-up of this action_id was removed, came from somebody else, or is about a contact or deal the person no longer sees", body = ErrorBody),
        (status = 422, description = "Invalid action, due_on, due_time, assignee_id, contact_id, deal_id, property_id or note, or a visit that is not allowed", body = ErrorBody),
    )
)]
async fn register_follow_up(
    State(state): State<FollowUpState>,
    actor: Actor,
    body: Result<Json<RegisterFollowUpBody>, JsonRejection>,
) -> Result<(StatusCode, Json<FollowUpResponse>), UseCaseError> {
    let Json(body) = body?;
    let request: RegisterFollowUpRequest = body.try_into()?;
    // Turned off, the visits already scheduled go on: only a new one is refused.
    if request.fields.visit.is_some() && !state.visits_enabled {
        return Err(UseCaseError::validation(
            "visit",
            "As visitas não estão disponíveis agora.",
        ));
    }
    let response = state.register.handle(&actor, request).await?;
    let answer = state.answer(&actor, response.data).await?;
    Ok((StatusCode::CREATED, answer))
}

#[utoipa::path(
    put,
    path = "/follow-ups/{id}",
    tag = "follow_up",
    operation_id = "updateFollowUp",
    params(("id" = Uuid, Path)),
    request_body = FollowUpBody,
    responses(
        (status = 200, description = "Saved", body = FollowUpResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: already completed; refused, with the message to show: it is no longer as in seen", body = ErrorBody),
        (status = 422, description = "Invalid action, due_on, due_time, assignee_id, contact_id, deal_id, property_id or note, or a visit that is not allowed", body = ErrorBody),
    )
)]
async fn update_follow_up(
    State(state): State<FollowUpState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<FollowUpBody>, JsonRejection>,
) -> Result<Json<FollowUpResponse>, UseCaseError> {
    let id = follow_up_id(id)?;
    let Json(mut body) = body?;
    let seen = body.take_seen()?;
    let fields: FollowUpFields = body.try_into()?;
    let response = state
        .update
        .handle(&actor, UpdateFollowUpRequest { id, fields, seen })
        .await?;
    state.answer(&actor, response.data).await
}

#[utoipa::path(
    post,
    path = "/follow-ups/{id}/complete",
    tag = "follow_up",
    operation_id = "completeFollowUp",
    params(("id" = Uuid, Path)),
    request_body = CompleteFollowUpBody,
    responses(
        (status = 200, description = "Completed; the result, if any, is in the timeline of the deal or, without one, of the contact", body = FollowUpResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: already completed; refused, with the message to show: it is no longer as in seen", body = ErrorBody),
        (status = 422, description = "Invalid kind, text or visit_outcome, also of what is not a visit or, when it happened, of a day to come", body = ErrorBody),
    )
)]
async fn complete_follow_up(
    State(state): State<FollowUpState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<CompleteFollowUpBody>, JsonRejection>,
) -> Result<Json<FollowUpResponse>, UseCaseError> {
    let id = follow_up_id(id)?;
    let Json(body) = body?;
    let request = body.into_request(id)?;
    let response = state.complete.handle(&actor, request).await?;
    state.answer(&actor, response.data).await
}

#[utoipa::path(
    delete,
    path = "/follow-ups/{id}",
    tag = "follow_up",
    operation_id = "removeFollowUp",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed", body = FollowUpResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Already completed", body = ErrorBody),
    )
)]
async fn remove_follow_up(
    State(state): State<FollowUpState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<FollowUpResponse>, UseCaseError> {
    let id = follow_up_id(id)?;
    let response = state
        .remove
        .handle(&actor, RemoveFollowUpRequest { id })
        .await?;
    state.answer(&actor, response.data).await
}

#[utoipa::path(
    get,
    path = "/properties/{id}/visits",
    tag = "follow_up",
    operation_id = "listPropertyVisits",
    description = "The visits to this property that the person sees, by the rule of the follow-ups. state=scheduled, or without it, is the open ones, late too, the earliest first; state=happened is the ones completed as happened since the visits record it, the last first. meta.total and customers count only what the person sees, and nothing says whether there are others",
    params(("id" = Uuid, Path), ListPropertyVisitsQuery),
    responses(
        (status = 200, description = "OK", body = PropertyVisitListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person does not see this property, it was removed, or the visits of a property are off", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_visits(
    State(use_case): State<Arc<ListPropertyVisitsUseCase>>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListPropertyVisitsQuery>, QueryRejection>,
) -> Result<Json<PropertyVisitListResponse>, UseCaseError> {
    let Path(property_id) = id.map_err(|_| UseCaseError::NotFound("property"))?;
    let Query(query) = query?;
    let request = ListPropertyVisitsRequest {
        property_id,
        state: query.state.into(),
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = use_case.handle(&actor, request).await?;
    Ok(Json(response.into()))
}
