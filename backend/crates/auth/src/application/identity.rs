use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::current_password::CurrentPasswordCheck;
use crate::application::rate_limiter::Reservation;
use crate::application::repositories::traits::{TwoFactorRepository, UserRepository};
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::{SecondFactor, User};

pub struct IdentityCheck {
    pub user_repository: Arc<dyn UserRepository>,
    pub two_factor_repository: Arc<dyn TwoFactorRepository>,
    pub current_password: CurrentPasswordCheck,
    pub codes: TwoFactorCodes,
}

/// Checked and not yet spent: `spend_identity` checks it again in the transaction of what cannot be undone,
/// and `finish` gives the attempt back.
pub struct ConfirmedIdentity {
    pub(crate) user: User,
    pub(crate) session_id: Uuid,
    pub(crate) second: Option<CheckedFactor>,
}

pub(crate) struct CheckedFactor {
    pub two_factor_id: Uuid,
    pub factor: SecondFactor,
    attempt: Reservation,
}

pub fn missing_code() -> UseCaseError {
    UseCaseError::validation("code", "Digite o código da verificação em duas etapas.")
}

impl IdentityCheck {
    pub async fn confirm(
        &self,
        signed_in: &SignedInUser,
        password: &str,
        code: Option<&str>,
        ip_subject: &str,
        now: OffsetDateTime,
    ) -> Result<ConfirmedIdentity, UseCaseError> {
        let user = self
            .user_repository
            .find_by_id(signed_in.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        self.current_password
            .check(&user, password, ip_subject)
            .await?;
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user.id())
            .await?
            .filter(|two_factor| two_factor.is_enabled());
        let session_id = signed_in.session_id;
        let Some(two_factor) = two_factor else {
            return Ok(ConfirmedIdentity {
                user,
                session_id,
                second: None,
            });
        };
        let code = code.filter(|code| !code.trim().is_empty());
        let code = code.ok_or_else(missing_code)?;
        let attempt = self.codes.reserve_attempt(user.id(), now).await?;
        let Some(factor) = self.codes.find(&two_factor, code, now)? else {
            return Err(self
                .codes
                .refuse_attempt(&user, &attempt, now, UseCaseError::CodeInvalid)
                .await);
        };
        Ok(ConfirmedIdentity {
            user,
            session_id,
            second: Some(CheckedFactor {
                two_factor_id: two_factor.id(),
                factor,
                attempt,
            }),
        })
    }

    /// Only a code that no longer served counts as a wrong one.
    pub async fn finish<T>(
        &self,
        identity: ConfirmedIdentity,
        ended: Result<T, UseCaseError>,
        now: OffsetDateTime,
    ) -> Result<T, UseCaseError> {
        let Some(CheckedFactor { attempt, .. }) = identity.second else {
            return ended;
        };
        if let Err(refusal @ UseCaseError::CodeInvalid) = ended {
            let user = &identity.user;
            return Err(self
                .codes
                .refuse_attempt(user, &attempt, now, refusal)
                .await);
        }
        // What was done is done, whatever happens to the count.
        if let Err(error) = self.codes.release_attempt(attempt).await {
            tracing::error!(%error, "a right code still counts as an attempt");
        }
        ended
    }
}
