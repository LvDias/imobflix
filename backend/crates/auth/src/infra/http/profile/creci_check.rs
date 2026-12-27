use axum::Json;
use axum::extract::{FromRequest, Request, State};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, Channel, ErrorBody, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::dto::ProfileResponse;
use super::{ProfileResult, ProfileState};
use crate::application::repositories::traits::creci_check_repository::AskedFrom;
use crate::application::usecases::creci_check::ask::AskCreciCheckRequest;
use crate::application::usecases::creci_check::get::CreciCheckView;
use crate::application::usecases::profile::get::GetProfileRequest;
use crate::enterprise::entities::creci_check::{CreciCheckEvent, Reason};

#[derive(Serialize, ToSchema)]
pub struct CreciCheckDto {
    /// not_asked, waiting, request_changed, checked, data_changed, refused or suspended
    #[schema(example = "waiting")]
    state: &'static str,
    /// What depends on the check is off, in any state: also while a new request waits after a suspension.
    is_barred: bool,
    /// The day it was asked for, while it waits, or decided. Null for not_asked.
    #[serde(with = "time::serde::rfc3339::option")]
    since: Option<OffsetDateTime>,
    /// Only of refused and suspended.
    #[schema(example = "not_found")]
    reason: Option<&'static str>,
    /// The text of our team, only with the reason other.
    message: Option<String>,
    /// What to fill in before asking, in the order of the screen.
    #[schema(example = json!(["full_name", "professional_name", "document", "creci_number", "creci_state", "creci_type", "creci_status", "creci_card"]))]
    missing: Vec<&'static str>,
    /// The last 20, newest first. Never who of our team it was.
    history: Vec<CreciCheckEventDto>,
}

#[derive(Serialize, ToSchema)]
struct CreciCheckEventDto {
    /// asked, card_opened, approved, refused or suspended
    #[schema(example = "asked")]
    event: &'static str,
    creci_number: String,
    creci_state: String,
    reason: Option<&'static str>,
    message: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

impl From<CreciCheckView> for CreciCheckDto {
    fn from(view: CreciCheckView) -> Self {
        let (reason, message) = parts(view.reason.as_ref());
        Self {
            state: view.state.as_str(),
            is_barred: view.is_barred,
            since: view.since,
            reason,
            message,
            missing: view.missing,
            history: view.events.into_iter().map(Into::into).collect(),
        }
    }
}

/// Without who of our team it was.
impl From<CreciCheckEvent> for CreciCheckEventDto {
    fn from(event: CreciCheckEvent) -> Self {
        let (reason, message) = parts(event.reason.as_ref());
        Self {
            event: event.kind.as_str(),
            creci_number: event.creci_number,
            creci_state: event.creci_state,
            reason,
            message,
            occurred_at: event.occurred_at,
        }
    }
}

fn parts(reason: Option<&Reason>) -> (Option<&'static str>, Option<String>) {
    (
        reason.map(|reason| reason.code().as_str()),
        reason.and_then(Reason::message).map(Into::into),
    )
}

/// What the screen shows: with another version, what would be compared, or was accepted, is not what the person saw.
#[derive(Deserialize, ToSchema)]
pub struct CreciCheckRequestBody {
    identification_version: i32,
    creci_version: i32,
    /// Of the text of the question.
    consent_version: i32,
}

#[utoipa::path(
    post,
    path = "/profile/creci-check-requests",
    tag = "profile",
    operation_id = "requestCreciCheck",
    request_body = CreciCheckRequestBody,
    responses(
        (status = 200, description = "Our team may open the card from now on; the whole profile comes back", body = ProfileResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "The review is off, or does not reach this person", body = ErrorBody),
        (status = 409, description = "conflict: the profile was saved by another session. refused: already waiting or checked, or the text of the question is another", body = ErrorBody),
        (status = 422, description = "The first of the missing items, on its field", body = ErrorBody),
        (status = 429, description = "More than 5 requests today, with Retry-After", body = ErrorBody),
    )
)]
pub(super) async fn request_creci_check(
    State(state): State<ProfileState>,
    actor: Actor,
    signed_in: SignedInUser,
    request: Request,
) -> ProfileResult {
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    // Before the body, so that a wrong one does not say that the review exists.
    let reaches = state.context.creci_review_reaches(actor.user_id());
    if !reaches.await? {
        return Err(UseCaseError::NotFound("route"));
    }
    let Json(body) = Json::<CreciCheckRequestBody>::from_request(request, &()).await?;
    let from = AskedFrom {
        identification: body.identification_version,
        creci: body.creci_version,
    };
    let view = state.get.handle(&actor, GetProfileRequest).await?.data;
    let request = AskCreciCheckRequest {
        profile: &view.profile,
        from,
        consent_version: body.consent_version,
    };
    let check = state.ask_check.handle(&actor, &signed_in, request).await?;
    Ok(Json(ProfileResponse::new(view, Some(check))))
}
