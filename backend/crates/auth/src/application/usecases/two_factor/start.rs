use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::current_password::CurrentPasswordCheck;
use crate::application::repositories::traits::{TwoFactorRepository, UserRepository};
use crate::application::two_factor_codes::TwoFactorCodes;

const ISSUER: &str = "Imobflix";

pub struct StartTwoFactorRequest {
    pub current_password: String,
    pub ip_subject: String,
}

pub struct TwoFactorSetup {
    pub secret: String,
    pub otpauth_uri: String,
}

pub struct StartTwoFactorResponse {
    pub data: TwoFactorSetup,
}

pub struct StartTwoFactorUseCase {
    user_repository: Arc<dyn UserRepository>,
    two_factor_repository: Arc<dyn TwoFactorRepository>,
    current_password: CurrentPasswordCheck,
    codes: TwoFactorCodes,
}

impl StartTwoFactorUseCase {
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
        user: &SignedInUser,
        request: StartTwoFactorRequest,
    ) -> Result<StartTwoFactorResponse, UseCaseError> {
        let user = self
            .user_repository
            .find_by_id(user.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        self.current_password
            .check(&user, &request.current_password, &request.ip_subject)
            .await?;
        let (two_factor, secret) = self.codes.start(user.id())?;
        if !self
            .two_factor_repository
            .start_setup(&two_factor, clock::now())
            .await?
        {
            return Err(UseCaseError::Conflict("two_factor already enabled".into()));
        }
        Ok(StartTwoFactorResponse {
            data: TwoFactorSetup {
                otpauth_uri: format!(
                    "otpauth://totp/{ISSUER}:{}?secret={secret}&issuer={ISSUER}",
                    percent_encoded(user.email().address())
                ),
                secret,
            },
        })
    }
}

fn percent_encoded(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::two_factor::fixture::{Fixture, PASSWORD};

    #[tokio::test]
    async fn the_secret_exists_only_after_the_right_password() {
        let fixture = Fixture::new();
        let refused = fixture.try_start("errada1!errada").await.err().unwrap();
        assert_eq!(refused.body().error.field.unwrap(), "current_password");
        assert_eq!(refused.status(), 422);
        assert!(fixture.stored().await.is_none());

        let setup = fixture.try_start(PASSWORD).await.unwrap().data;
        assert_eq!(
            setup.otpauth_uri,
            format!(
                "otpauth://totp/Imobflix:ana%2Bcrm%40example.com?secret={}&issuer=Imobflix",
                setup.secret
            )
        );
        let stored = fixture.stored().await.unwrap();
        assert!(!stored.is_enabled());
        assert!(
            !stored
                .encrypted_secret()
                .windows(8)
                .any(|part| setup.secret.as_bytes().starts_with(part))
        );
    }

    #[tokio::test]
    async fn each_attempt_gets_a_new_secret_and_an_enabled_one_is_kept() {
        let fixture = Fixture::new();
        let first = fixture.start().await;
        let second = fixture.start().await;
        assert_ne!(first.secret, second.secret);

        fixture.enable().await;
        let refused = fixture.try_start(PASSWORD).await;
        assert!(matches!(refused.err(), Some(UseCaseError::Conflict(_))));
        assert!(fixture.stored().await.unwrap().is_enabled());
    }

    #[tokio::test]
    async fn wrong_passwords_are_limited_like_failed_sign_ins() {
        let fixture = Fixture::new();
        for _ in 0..5 {
            assert!(fixture.try_start("errada1!errada").await.is_err());
        }
        assert!(matches!(
            fixture.try_start(PASSWORD).await.err(),
            Some(UseCaseError::RateLimited { .. })
        ));
    }
}
