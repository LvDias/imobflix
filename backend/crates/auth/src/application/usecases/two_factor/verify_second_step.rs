use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::pending_flow::SECOND_STEP;
use crate::application::ports::{HashPurpose, Secrets};
use crate::application::repositories::traits::{TwoFactorRepository, UserRepository};
use crate::application::session_starter::{SessionStarter, StartedSession};
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::{PersonEvent, PersonEventKind, SecondFactor, TwoFactor};
use crate::enterprise::value_objects::Device;

const TICKET: HashPurpose<'static> = HashPurpose::Token("second_step");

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
    secrets: Arc<dyn Secrets>,
    codes: TwoFactorCodes,
    session_starter: SessionStarter,
}

impl VerifySecondStepUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        two_factor_repository: Arc<dyn TwoFactorRepository>,
        secrets: Arc<dyn Secrets>,
        codes: TwoFactorCodes,
        session_starter: SessionStarter,
    ) -> Self {
        Self {
            user_repository,
            two_factor_repository,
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
        let user_id = SECOND_STEP.read(self.secrets.as_ref(), &request.token, now)?;
        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .filter(|user| SECOND_STEP.is_bound_to(self.secrets.as_ref(), &request.token, user))
            .ok_or(UseCaseError::Unauthorized)?;
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user_id)
            .await?
            .filter(|two_factor| two_factor.is_enabled())
            .ok_or(UseCaseError::Unauthorized)?;
        let reservation = self.codes.reserve_attempt(user_id, now).await?;
        let ticket_hash = self.secrets.hash(TICKET, &request.token);
        let factor = self.codes.find(&two_factor, &request.code, now)?;
        let is_recovery_code = !matches!(factor, Some(SecondFactor::Totp { .. }));
        let mut left = None;
        if let Some(factor) = factor {
            let event = is_recovery_code
                .then(|| PersonEvent::new(PersonEventKind::RecoveryCodeUsed, user_id, None, now));
            left = self
                .two_factor_repository
                .consume(two_factor.id(), factor, &ticket_hash, now, event.as_ref())
                .await?;
        }
        if left.is_none() && is_recovery_code {
            left = self
                .left_after_same_attempt(&two_factor, &ticket_hash, &request.code)
                .await?;
        }
        let Some(left) = left else {
            return Err(self
                .codes
                .refuse_attempt(&user, &reservation, now, UseCaseError::CodeInvalid)
                .await);
        };
        self.codes.release_attempt(reservation).await?;

        let device = Device::from_user_agent(&request.user_agent);
        let started = self.session_starter.start(&user, device, now).await?;
        Ok(VerifySecondStepResponse {
            data: started,
            recovery_codes_left: is_recovery_code.then_some(left),
        })
    }

    /// The answer of an attempt may be lost after its code was used: repeated with the same ticket, it still counts.
    /// The ticket was already checked, so this ends with its 10 minutes.
    // shortcut: two sign-ins of one person in the same second get equal tickets, give them a random part if that matters
    async fn left_after_same_attempt(
        &self,
        two_factor: &TwoFactor,
        ticket_hash: &str,
        code: &str,
    ) -> Result<Option<u64>, UseCaseError> {
        let used = self
            .two_factor_repository
            .find_used_by_ticket(two_factor.id(), ticket_hash)
            .await?;
        if self.codes.find_recovery_code(&used, code).is_none() {
            return Ok(None);
        }
        let current = self
            .two_factor_repository
            .find_by_user_id(two_factor.user_id())
            .await?
            .filter(|current| current.id() == two_factor.id());
        Ok(current.map(|current| current.unused_recovery_codes().len() as u64))
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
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
        let other = fixture.second_step_token(clock::now() - Duration::MINUTE);
        for (token, used) in [
            (&token, &app_code),
            (&token, &fixture.code(&secret, 0)),
            (&other, &recovery_codes[3]),
        ] {
            assert!(matches!(
                fixture.try_verify(token, used).await.err(),
                Some(UseCaseError::CodeInvalid)
            ));
        }
        assert_eq!(fixture.sessions.active().len(), 2);
        let events = fixture.two_factors.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].kind, PersonEventKind::RecoveryCodeUsed);
    }

    #[tokio::test]
    async fn the_same_attempt_repeated_enters_again_and_uses_no_other_code() {
        let fixture = Fixture::new();
        let (_, recovery_codes) = fixture.enable().await;
        let token = fixture.second_step_token(clock::now());

        for _ in 0..7 {
            let entered = fixture.try_verify(&token, &recovery_codes[0]).await;
            assert_eq!(entered.unwrap().recovery_codes_left, Some(9));
        }
        let next = fixture.try_verify(&token, &recovery_codes[1]).await;
        assert_eq!(next.unwrap().recovery_codes_left, Some(8));

        let events = fixture.two_factors.events();
        let used = events
            .iter()
            .filter(|event| event.kind == PersonEventKind::RecoveryCodeUsed);
        assert_eq!(used.count(), 2);
    }

    #[tokio::test]
    async fn a_used_code_enters_again_only_while_its_ticket_lives() {
        let now = clock::now();
        for (issued_at, enters) in [
            (now - SECOND_STEP.lifetime + Duration::MINUTE, true),
            (now - SECOND_STEP.lifetime, false),
        ] {
            let fixture = Fixture::new();
            let (_, recovery_codes) = fixture.enable().await;
            let token = fixture.second_step_token(issued_at);
            let stored = fixture.stored().await.unwrap();
            let factor = SecondFactor::RecoveryCode {
                id: stored.unused_recovery_codes()[0].id,
            };
            let ticket_hash = fixture.secrets.hash(TICKET, &token);
            let left = fixture
                .two_factors
                .consume(stored.id(), factor, &ticket_hash, issued_at, None)
                .await;
            assert_eq!(left.unwrap(), Some(9));

            let entered = fixture.try_verify(&token, &recovery_codes[0]).await;

            match entered {
                Ok(entered) => assert!(enters && entered.recovery_codes_left == Some(9)),
                Err(error) => assert!(!enters && matches!(error, UseCaseError::Unauthorized)),
            }
        }
    }

    #[tokio::test]
    async fn a_token_expired_forged_or_from_another_password_is_refused() {
        let fixture = Fixture::new();
        let (secret, _) = fixture.enable().await;
        let code = fixture.code(&secret, 1);
        let now = clock::now();
        let expired = fixture.second_step_token(now - SECOND_STEP.lifetime);
        let valid = fixture.second_step_token(now - SECOND_STEP.lifetime + Duration::MINUTE);
        let (unbound, _) = valid.rsplit_once('.').unwrap();
        let old_password = SECOND_STEP.issue(
            fixture.secrets.as_ref(),
            &fixture.user_with("fake:old"),
            now,
        );

        for token in ["", "a.b", &expired, unbound, &old_password, &valid[1..]] {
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
