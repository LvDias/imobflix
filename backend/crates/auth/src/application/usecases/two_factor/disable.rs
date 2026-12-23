use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use super::get::TwoFactorStatus;
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::repositories::traits::{TwoFactorRepository, UserRepository};
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::{Notice, NoticeKind, PersonEvent, PersonEventKind};

pub struct DisableTwoFactorRequest {
    pub current_password: String,
    pub code: String,
    pub ip_subject: String,
}

pub struct DisableTwoFactorResponse {
    pub data: TwoFactorStatus,
}

pub struct DisableTwoFactorUseCase {
    user_repository: Arc<dyn UserRepository>,
    two_factor_repository: Arc<dyn TwoFactorRepository>,
    current_password: CurrentPasswordCheck,
    codes: TwoFactorCodes,
}

impl DisableTwoFactorUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        two_factor_repository: Arc<dyn TwoFactorRepository>,
        current_password: CurrentPasswordCheck,
        codes: TwoFactorCodes,
    ) -> Self {
        Self {
            user_repository,
            two_factor_repository,
            current_password,
            codes,
        }
    }

    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
        request: DisableTwoFactorRequest,
    ) -> Result<DisableTwoFactorResponse, UseCaseError> {
        let user = self
            .user_repository
            .find_by_id(signed_in.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user.id())
            .await?
            .filter(|two_factor| two_factor.is_enabled())
            .ok_or_else(|| UseCaseError::Conflict("two_factor already disabled".into()))?;
        let now = clock::now();
        let password_matches = match self
            .current_password
            .check(&user, &request.current_password, &request.ip_subject)
            .await
        {
            Ok(()) => true,
            Err(UseCaseError::Validation { .. }) => false,
            Err(error) => return Err(error),
        };
        let reservation = self.codes.reserve_attempt(user.id(), now).await?;
        let refusal = || {
            self.codes
                .refuse_attempt(&user, &reservation, now, refused())
        };
        let factor = self
            .codes
            .find(&two_factor, &request.code, now)?
            .filter(|_| password_matches);
        let Some(factor) = factor else {
            return Err(refusal().await);
        };
        let event = PersonEvent::by(signed_in, PersonEventKind::TwoFactorDisabled, now);
        if !self
            .two_factor_repository
            .disable(
                two_factor.id(),
                factor,
                now,
                &event,
                &Notice::new(&user, NoticeKind::TwoFactorDisabled, now),
            )
            .await?
        {
            return Err(refusal().await);
        }
        self.codes.release_attempt(reservation).await?;
        Ok(DisableTwoFactorResponse {
            data: TwoFactorStatus::default(),
        })
    }
}

fn refused() -> UseCaseError {
    UseCaseError::Validation {
        field: None,
        message: "Senha ou código incorretos.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::two_factor::fixture::{Fixture, PASSWORD};

    #[tokio::test]
    async fn the_error_never_says_whether_the_password_or_the_code_was_wrong() {
        let fixture = Fixture::new();
        let (secret, _) = fixture.enable().await;
        let right_code = fixture.code(&secret, 1);

        let mut bodies = Vec::new();
        for (password, code) in [
            ("errada1!errada", right_code.as_str()),
            (PASSWORD, "abc"),
            ("errada1!errada", "abc"),
            (PASSWORD, &fixture.code(&secret, 0)),
        ] {
            let error = fixture.try_disable(password, code).await.err().unwrap();
            assert_eq!(error.status(), 422);
            bodies.push(serde_json::to_value(error.body()).unwrap());
        }
        assert!(bodies.iter().all(|body| *body == bodies[0]));
        assert!(fixture.stored().await.is_some());

        let disabled = fixture.try_disable(PASSWORD, &right_code).await.unwrap();
        assert!(!disabled.data.enabled);
        assert!(fixture.stored().await.is_none());
        assert_eq!(
            fixture.two_factors.events()[1].kind,
            PersonEventKind::TwoFactorDisabled
        );
        let kinds: Vec<NoticeKind> = fixture
            .two_factors
            .notices()
            .iter()
            .map(|notice| notice.kind)
            .collect();
        assert_eq!(
            kinds,
            [NoticeKind::TwoFactorEnabled, NoticeKind::TwoFactorDisabled]
        );
        assert!(matches!(
            fixture.try_disable(PASSWORD, &right_code).await.err(),
            Some(UseCaseError::Conflict(_))
        ));
    }

    #[tokio::test]
    async fn a_recovery_code_works_only_with_the_password_and_is_not_spent_without_it() {
        let fixture = Fixture::new();
        let (_, recovery_codes) = fixture.enable().await;

        let refused = fixture
            .try_disable("errada1!errada", &recovery_codes[0])
            .await;
        assert!(refused.is_err());

        let disabled = fixture.try_disable(PASSWORD, &recovery_codes[0]).await;
        assert!(disabled.is_ok());
    }
}
