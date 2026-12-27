use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::limits::AuthLimits;
use crate::application::ports::PasswordHasher;
use crate::application::rate_limiter::RateLimiter;
use crate::enterprise::entities::User;

pub struct CurrentPasswordCheck {
    password_hasher: Arc<dyn PasswordHasher>,
    rate_limiter: Arc<RateLimiter>,
    limits: AuthLimits,
}

impl CurrentPasswordCheck {
    pub fn new(
        password_hasher: Arc<dyn PasswordHasher>,
        rate_limiter: Arc<RateLimiter>,
        limits: AuthLimits,
    ) -> Self {
        Self {
            password_hasher,
            rate_limiter,
            limits,
        }
    }

    pub async fn check(
        &self,
        user: &User,
        password: &str,
        ip_subject: &str,
    ) -> Result<(), UseCaseError> {
        let email = user.email().normalized();
        let email_and_ip = format!("{email}|{ip_subject}");
        // Apart from the sign-ins: only who is signed in counts here.
        let signed_in = format!("{email}|signed_in");
        let reservation = self
            .rate_limiter
            .reserve(
                &[
                    (self.limits.failed_sign_ins_per_email_and_ip, &email_and_ip),
                    (self.limits.failed_sign_ins_per_email, &signed_in),
                    (self.limits.failed_sign_ins_per_ip, ip_subject),
                ],
                clock::now(),
            )
            .await?;
        if !self
            .password_hasher
            .verify(password, Some(user.password_hash()))
            .await?
        {
            return Err(Self::wrong());
        }
        self.rate_limiter.release(reservation).await
    }

    pub fn wrong() -> UseCaseError {
        UseCaseError::validation("current_password", "Senha incorreta.")
    }
}
