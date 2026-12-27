pub mod dto;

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
    ListMadeReferralsQuery, MadeReferralListResponse, ReferralResponse, RemoveReferralBody,
    SaveReferralBody, SetReferralValidityBody,
};
use super::contact::contact_id;
use crate::application::repositories::traits::ReferralToSave;
use crate::application::usecases::referral::get::{GetReferralRequest, GetReferralUseCase};
use crate::application::usecases::referral::list_made::{
    ListMadeReferralsRequest, ListMadeReferralsUseCase,
};
use crate::application::usecases::referral::remove::{
    RemoveReferralRequest, RemoveReferralUseCase,
};
use crate::application::usecases::referral::save::SaveReferralUseCase;
use crate::application::usecases::referral::set_validity::{
    SetReferralValidityRequest, SetReferralValidityUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresReferralRepository;

#[derive(OpenApi)]
#[openapi(paths(
    get_referral,
    save_referral,
    remove_referral,
    set_referral_validity,
    list_made_referrals
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ReferralState {
    get: Arc<GetReferralUseCase>,
    save: Arc<SaveReferralUseCase>,
    remove: Arc<RemoveReferralUseCase>,
    set_validity: Arc<SetReferralValidityUseCase>,
    list_made: Arc<ListMadeReferralsUseCase>,
}

/// None of these exists while the referrals are off.
pub fn router(context: &CustomersContext) -> Router {
    if !context.referrals_enabled {
        return Router::new();
    }
    let referrals = Arc::new(PostgresReferralRepository::new(context.pool.clone()));
    Router::new()
        .route(
            "/contacts/{id}/referral",
            get(get_referral).put(save_referral),
        )
        .route("/contacts/{id}/referral/remove", post(remove_referral))
        .route(
            "/contacts/{id}/referral/validity",
            put(set_referral_validity),
        )
        .route("/contacts/{id}/referrals-made", get(list_made_referrals))
        .with_state(ReferralState {
            get: Arc::new(GetReferralUseCase::new(
                referrals.clone(),
                context.members.clone(),
            )),
            save: Arc::new(SaveReferralUseCase::new(referrals.clone())),
            remove: Arc::new(RemoveReferralUseCase::new(referrals.clone())),
            set_validity: Arc::new(SetReferralValidityUseCase::new(referrals.clone())),
            list_made: Arc::new(ListMadeReferralsUseCase::new(referrals)),
        })
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/referral",
    tag = "contact",
    operation_id = "getReferral",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Who referred the customer. data is null when nobody was recorded", body = ReferralResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
    )
)]
async fn get_referral(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ReferralResponse>, UseCaseError> {
    let contact_id = contact_id(id)?;
    let response = state
        .get
        .handle(&actor, GetReferralRequest { contact_id })
        .await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    put,
    path = "/contacts/{id}/referral",
    tag = "contact",
    operation_id = "saveReferral",
    params(("id" = Uuid, Path)),
    request_body = SaveReferralBody,
    responses(
        (status = 204, description = "Records, changes who referred, or changes the note. The date is of the server, and a change keeps it"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 409, description = "conflict: somebody saved it first; refused: the reader does not see who referred, the same whoever they are", body = ErrorBody),
        (status = 422, description = "Field referrer_id: a customer that this person does not see, or the customer itself; reason: missing to change who referred", body = ErrorBody),
    )
)]
async fn save_referral(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SaveReferralBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let contact_id = contact_id(id)?;
    let Json(body) = body?;
    let request = ReferralToSave {
        contact_id,
        referrer_id: body.referrer_id,
        note: body.note,
        version: body.version,
        reason: body.reason,
    };
    state.save.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/referral/remove",
    tag = "contact",
    operation_id = "removeReferral",
    params(("id" = Uuid, Path)),
    request_body = RemoveReferralBody,
    responses(
        (status = 204, description = "Removed. The history of the customer keeps who and when"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 409, description = "As in saveReferral", body = ErrorBody),
        (status = 422, description = "Field reason: missing or too long", body = ErrorBody),
    )
)]
async fn remove_referral(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RemoveReferralBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let contact_id = contact_id(id)?;
    let Json(body) = body?;
    let request = RemoveReferralRequest {
        contact_id,
        version: body.version,
        reason: body.reason,
    };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/contacts/{id}/referral/validity",
    tag = "contact",
    operation_id = "setReferralValidity",
    params(("id" = Uuid, Path)),
    request_body = SetReferralValidityBody,
    responses(
        (status = 204, description = "Marked as not valid, or valid again, which forgets the reason"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 409, description = "As in saveReferral", body = ErrorBody),
        (status = 422, description = "Field reason: missing or too long", body = ErrorBody),
    )
)]
async fn set_referral_validity(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SetReferralValidityBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let contact_id = contact_id(id)?;
    let Json(body) = body?;
    let request = SetReferralValidityRequest {
        contact_id,
        version: body.version,
        is_valid: body.is_valid,
        reason: body.reason,
    };
    state.set_validity.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/referrals-made",
    tag = "contact",
    operation_id = "listMadeReferrals",
    params(("id" = Uuid, Path), ListMadeReferralsQuery),
    responses(
        (status = 200, description = "The customers that this one referred and that the reader sees, the newest first. meta.total is how many were sent", body = MadeReferralListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_made_referrals(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListMadeReferralsQuery>, QueryRejection>,
) -> Result<Json<MadeReferralListResponse>, UseCaseError> {
    let referrer_id = contact_id(id)?;
    let Query(query) = query?;
    let request = ListMadeReferralsRequest {
        referrer_id,
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list_made.handle(&actor, request).await?;
    Ok(Json(response.into()))
}
