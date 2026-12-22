use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, UseCaseError, clock};

use super::two_factor_event;
use crate::application::ports::Secrets;
use crate::application::repositories::traits::{
    MembershipRepository, TwoFactorRepository, UserRepository,
};
use crate::application::second_step;
use crate::application::session_starter::{SessionStarter, StartedSession};
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::SecondFactor;
use crate::enterprise::value_objects::Device;

pub struct VerifySecondStepRequest {
    pub token: String,
    pub code: String,
    pub user_agent: String,
}

pub struct VerifySecondStepResponse {
    pub data: StartedSession,
    pub recovery_codes_left: Option<u64>,
}

pub struct VerifySecondStepUseCase {
    user_repository: Arc<dyn UserRepository>,
    two_factor_repository: Arc<dyn TwoFactorRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    secrets: Arc<dyn Secrets>,
    codes: TwoFactorCodes,
    session_starter: SessionStarter,
}

impl VerifySecondStepUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        two_factor_repository: Arc<dyn TwoFactorRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
        secrets: Arc<dyn Secrets>,
        codes: TwoFactorCodes,
        session_starter: SessionStarter,
    ) -> Self {
        Self {
            user_repository,
            two_factor_repository,
            membership_repository,
            secrets,
            codes,
            session_starter,
        }
    }

    pub async fn handle(
        &self,
        request: VerifySecondStepRequest,
    ) -> Result<VerifySecondStepResponse, UseCaseError> {
        let now = clock::now();
        let user_id = second_step::read(self.secrets.as_ref(), &request.token, now)?;
        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .filter(|user| second_step::is_bound_to(self.secrets.as_ref(), &request.token, user))
            .ok_or(UseCaseError::Unauthorized)?;
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user_id)
            .await?
            .filter(|two_factor| two_factor.is_enabled())
            .ok_or(UseCaseError::Unauthorized)?;
        let reservation = self.codes.reserve_attempt(user_id, now).await?;
        let refusal = || {
            self.codes
                .refuse_attempt(&user, &reservation, now, UseCaseError::CodeInvalid)
        };
        let Some(factor) = self.codes.find(&two_factor, &request.code, now)? else {
            return Err(refusal().await);
        };
        let is_recovery_code = matches!(factor, SecondFactor::RecoveryCode { .. });
        let event = if is_recovery_code {
            two_factor_event(
                self.membership_repository.as_ref(),
                AuditAction::Updated,
                user_id,
                two_factor.id(),
                AuditChanges::new().value("recovery_code", "used"),
            )
            .await?
        } else {
            None
        };
        let Some(left) = self
            .two_factor_repository
            .consume(two_factor.id(), factor, now, event.as_ref())
            .await?
        else {
            return Err(refusal().await);
        };
        self.codes.release_attempt(reservation).await?;

        let device = Device::from_user_agent(&request.user_agent);
        let started = self.session_starter.start(&user, device, now).await?;
        Ok(VerifySecondStepResponse {
            data: started,
            recovery_codes_left: is_recovery_code.then_some(left),
        })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::pending_flow::SECOND_STEP;
    use crate::application::usecases::two_factor::fixture::Fixture;
    use crate::enterprise::entities::NoticeKind;

    #[tokio::test]
    async fn each_code_opens_one_session() {
        let fixture = Fixture::new();
        let (secret, recovery_codes) = fixture.enable().await;
        let token = fixture.second_step_token(clock::now());
        let app_code = fixture.code(&secret, 1);

        let started = fixture.try_verify(&token, &app_code).await.unwrap();
        assert_eq!(started.recovery_codes_left, None);
        let started = fixture.try_verify(&token, &recovery_codes[3]).await;
        assert_eq!(started.unwrap().recovery_codes_left, Some(9));
        for used in [&app_code, &recovery_codes[3], &fixture.code(&secret, 0)] {
            assert!(matches!(
                fixture.try_verify(&token, used).await.err(),
                Some(UseCaseError::CodeInvalid)
            ));
        }
        assert_eq!(fixture.sessions.active().len(), 2);
        let events = fixture.two_factors.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].payload["changes"]["recovery_code"], "used");
    }

    #[tokio::test]
    async fn a_token_expired_forged_or_from_another_password_is_refused() {
        let fixture = Fixture::new();
        let (secret, _) = fixture.enable().await;
        let code = fixture.code(&secret, 1);
        let now = clock::now();
        let expired = fixture.second_step_token(now - SECOND_STEP.lifetime);
        let valid = fixture.second_step_token(now - SECOND_STEP.lifetime + Duration::MINUTE);
        let unbound = SECOND_STEP.issue(fixture.secrets.as_ref(), fixture.user.id(), now);
        let old_password = second_step::issue(
            fixture.secrets.as_ref(),
            &fixture.user_with("fake:old"),
            now,
        );

        for token in ["", "a.b", &expired, &unbound, &old_password, &valid[1..]] {
            assert!(matches!(
                fixture.try_verify(token, &code).await.err(),
                Some(UseCaseError::Unauthorized)
            ));
        }
        assert!(fixture.try_verify(&valid, &code).await.is_ok());
    }

    #[tokio::test]
    async fn app_and_recovery_codes_share_one_limit() {
        let fixture = Fixture::new();
        let (secret, _) = fixture.enable().await;
        let token = fixture.second_step_token(clock::now());
        for wrong in ["abc", "a1b2-c3d4-e5f6", "abc", "a1b2-c3d4-e5f6", "abc"] {
            assert!(fixture.notices.pending().is_empty());
            assert!(matches!(
                fixture.try_verify(&token, wrong).await.err(),
                Some(UseCaseError::CodeInvalid)
            ));
        }
        assert!(matches!(
            fixture
                .try_verify(&token, &fixture.code(&secret, 1))
                .await
                .err(),
            Some(UseCaseError::RateLimited { .. })
        ));
        assert!(fixture.sessions.active().is_empty());
        let notices = fixture.notices.pending();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, NoticeKind::SecondStepBlocked);
        assert_eq!(notices[0].recipient, "ana+crm@example.com");
    }
}
