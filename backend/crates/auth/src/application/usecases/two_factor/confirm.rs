use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, SignedInUser, UseCaseError, clock};

use super::two_factor_event;
use crate::application::repositories::traits::{
    MembershipRepository, TwoFactorRepository, UserRepository,
};
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::{Notice, NoticeKind};

pub struct ConfirmTwoFactorRequest {
    pub code: String,
}

pub struct ConfirmTwoFactorResponse {
    pub data: Vec<String>,
}

pub struct ConfirmTwoFactorUseCase {
    user_repository: Arc<dyn UserRepository>,
    two_factor_repository: Arc<dyn TwoFactorRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    codes: TwoFactorCodes,
}

impl ConfirmTwoFactorUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        two_factor_repository: Arc<dyn TwoFactorRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
        codes: TwoFactorCodes,
    ) -> Self {
        Self {
            user_repository,
            two_factor_repository,
            membership_repository,
            codes,
        }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: ConfirmTwoFactorRequest,
    ) -> Result<ConfirmTwoFactorResponse, UseCaseError> {
        let not_pending = || UseCaseError::Conflict("no two_factor setup in progress".into());
        let user = self
            .user_repository
            .find_by_id(user.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let pending = self
            .two_factor_repository
            .find_by_user_id(user.id())
            .await?
            .filter(|two_factor| !two_factor.is_enabled())
            .ok_or_else(not_pending)?;
        let now = clock::now();
        let reservation = self.codes.reserve_attempt(user.id(), now).await?;
        let step = self
            .codes
            .totp_step(&pending, &request.code, now)?
            .ok_or(UseCaseError::CodeInvalid)?;
        self.codes.release_attempt(reservation).await?;

        let (shown, stored) = self.codes.generate_recovery_codes()?;
        let event = two_factor_event(
            self.membership_repository.as_ref(),
            AuditAction::Created,
            user.id(),
            pending.id(),
            AuditChanges::new(),
        )
        .await?;
        if !self
            .two_factor_repository
            .enable(
                pending.id(),
                step,
                &stored,
                now,
                event.as_ref(),
                &Notice::new(&user, NoticeKind::TwoFactorEnabled, now),
            )
            .await?
        {
            return Err(not_pending());
        }
        Ok(ConfirmTwoFactorResponse { data: shown })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::two_factor::fixture::Fixture;

    #[tokio::test]
    async fn only_a_valid_code_turns_it_on_and_shows_ten_recovery_codes() {
        let fixture = Fixture::new();
        assert!(matches!(
            fixture.try_confirm("000000").await.err(),
            Some(UseCaseError::Conflict(_))
        ));

        let setup = fixture.start().await;
        let wrong = fixture.try_confirm("abc").await;
        assert!(matches!(wrong.err(), Some(UseCaseError::CodeInvalid)));
        assert!(!fixture.stored().await.unwrap().is_enabled());
        assert!(fixture.two_factors.events().is_empty());
        assert!(fixture.two_factors.notices().is_empty());

        let shown = fixture
            .try_confirm(&fixture.code(&setup.secret, 0))
            .await
            .unwrap()
            .data;
        assert_eq!(shown.len(), 10);
        assert!(fixture.stored().await.unwrap().is_enabled());
        let events = fixture.two_factors.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["action"], "created");
        assert_eq!(events[0].payload["entity"], "two_factor");
        assert_eq!(events[0].payload["changes"], serde_json::json!({}));
        let notices = fixture.two_factors.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, NoticeKind::TwoFactorEnabled);
        assert_eq!(notices[0].recipient, "ana+crm@example.com");
    }

    #[tokio::test]
    async fn the_code_of_an_abandoned_setup_is_refused() {
        let fixture = Fixture::new();
        let abandoned = fixture.start().await;
        fixture.start().await;

        let refused = fixture
            .try_confirm(&fixture.code(&abandoned.secret, 0))
            .await;

        assert!(matches!(refused.err(), Some(UseCaseError::CodeInvalid)));
    }
}
