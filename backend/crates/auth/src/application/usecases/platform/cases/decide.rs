use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use uuid::Uuid;

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::platform_case_repository::{
    CaseFacts, Decide, PlatformCaseRepository,
};
use crate::enterprise::entities::creci_check::{Evidence, own_creci};
use crate::enterprise::value_objects::{CreciCheckReason, CreciCheckSource, RateLimit};

pub struct ApproveCreciCheckRequest {
    pub version: i64,
    pub source: String,
    pub confirms_registration: bool,
    pub confirms_name: bool,
    pub confirms_active: bool,
    pub confirms_card: bool,
    pub same_number: bool,
}

pub struct RefuseCreciCheckRequest {
    pub version: i64,
    pub reason: String,
    pub message: Option<String>,
}

pub struct SuspendCreciCheckRequest {
    pub reason: String,
    pub message: Option<String>,
}

pub struct DecideCreciCheckUseCase {
    pub repository: Arc<dyn PlatformCaseRepository>,
    pub rate_limiter: Arc<RateLimiter>,
    pub decisions_per_team_user: RateLimit,
}

impl DecideCreciCheckUseCase {
    pub async fn approve(
        &self,
        team: &SignedInUser,
        user_id: Uuid,
        request: ApproveCreciCheckRequest,
    ) -> Result<(), UseCaseError> {
        let source = CreciCheckSource::parse("source", &request.source)?;
        confirmed("confirms_registration", request.confirms_registration)?;
        confirmed("confirms_name", request.confirms_name)?;
        confirmed("confirms_active", request.confirms_active)?;
        let team_user_id = team.user_id;
        self.decide(team, user_id, &move |facts: CaseFacts| {
            let evidence = Evidence {
                version: request.version,
                saw_same_number: request.same_number,
                same_number_now: facts.same_number,
                card_opened_at: facts.card_shown_at,
            };
            let has_card = facts.check.waiting.is_some();
            let approved =
                facts
                    .check
                    .approve(facts.state, source, &evidence, team_user_id, clock::now())?;
            if has_card {
                confirmed("confirms_card", request.confirms_card)?;
            }
            Ok(Some(approved))
        })
        .await
    }

    pub async fn refuse(
        &self,
        team: &SignedInUser,
        user_id: Uuid,
        request: RefuseCreciCheckRequest,
    ) -> Result<(), UseCaseError> {
        let reason = CreciCheckReason::parse("reason", &request.reason)?;
        let team_user_id = team.user_id;
        self.decide(team, user_id, &move |facts: CaseFacts| {
            let message = request.message.clone();
            let now = clock::now();
            let refused = facts.check.refuse(
                facts.state,
                request.version,
                reason,
                message,
                team_user_id,
                now,
            )?;
            Ok(Some(refused))
        })
        .await
    }

    pub async fn suspend(
        &self,
        team: &SignedInUser,
        user_id: Uuid,
        request: SuspendCreciCheckRequest,
    ) -> Result<(), UseCaseError> {
        let reason = CreciCheckReason::parse("reason", &request.reason)?;
        let team_user_id = team.user_id;
        self.decide(team, user_id, &move |facts: CaseFacts| {
            let message = request.message.clone();
            let was_ever_approved = facts.was_ever_approved;
            facts.check.suspend(
                was_ever_approved,
                reason,
                message,
                team_user_id,
                clock::now(),
            )
        })
        .await
    }

    async fn decide(
        &self,
        team: &SignedInUser,
        user_id: Uuid,
        decide: Decide<'_>,
    ) -> Result<(), UseCaseError> {
        let _ = self
            .rate_limiter
            .reserve(
                &[(self.decisions_per_team_user, &team.user_id.to_string())],
                clock::now(),
            )
            .await?;
        let of_somebody_else = |facts: CaseFacts| match facts.is_own {
            true => Err(own_creci()),
            false => decide(facts),
        };
        self.repository
            .decide(user_id, team, &of_somebody_else)
            .await
    }
}

fn confirmed(field: &str, is_confirmed: bool) -> Result<(), UseCaseError> {
    match is_confirmed {
        true => Ok(()),
        false => Err(UseCaseError::validation(field, "Confirme para aprovar.")),
    }
}
