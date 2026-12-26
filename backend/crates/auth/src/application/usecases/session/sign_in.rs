use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::known_browser;
use crate::application::limits::AuthLimits;
use crate::application::ports::{PasswordHasher, Secrets};
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{TwoFactorRepository, UserRepository};
use crate::application::session_starter::{SessionStarter, StartedSession};
use crate::enterprise::entities::User;
use crate::enterprise::value_objects::{Device, Email};

pub struct SignInRequest {
    pub email: String,
    pub password: String,
    pub ip_subject: String,
    pub user_agent: String,
    pub known_browser: Option<String>,
}

pub struct SignInResponse {
    pub data: SignInOutcome,
    pub known_browser: String,
}

pub enum SignInOutcome {
    SignedIn(StartedSession),
    VerificationRequired { user: User },
    SecondStepRequired { user: User },
}

pub struct SignInUseCase {
    user_repository: Arc<dyn UserRepository>,
    two_factor_repository: Arc<dyn TwoFactorRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
    rate_limiter: Arc<RateLimiter>,
    limits: AuthLimits,
    session_starter: SessionStarter,
    secrets: Arc<dyn Secrets>,
}

impl SignInUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        two_factor_repository: Arc<dyn TwoFactorRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
        rate_limiter: Arc<RateLimiter>,
        limits: AuthLimits,
        session_starter: SessionStarter,
        secrets: Arc<dyn Secrets>,
    ) -> Self {
        Self {
            user_repository,
            two_factor_repository,
            password_hasher,
            rate_limiter,
            limits,
            session_starter,
            secrets,
        }
    }

    pub async fn handle(&self, request: SignInRequest) -> Result<SignInResponse, UseCaseError> {
        let email = Email::parse(&request.email)?;
        let now = clock::now();
        let email_and_ip = format!("{}|{}", email.normalized(), request.ip_subject);
        let user = self.user_repository.find_by_verified_email(&email).await?;
        let per_email = known_browser::limit_subject(
            self.secrets.as_ref(),
            &email,
            user.as_ref().map(|user| user.password_hash()),
            request.known_browser.as_deref(),
            now,
        );
        let reservation = self
            .rate_limiter
            .reserve(
                &[
                    (self.limits.failed_sign_ins_per_email_and_ip, &email_and_ip),
                    (self.limits.failed_sign_ins_per_email, &per_email),
                    (self.limits.failed_sign_ins_per_ip, &request.ip_subject),
                ],
                now,
            )
            .await?;
        let password_matches = self
            .password_hasher
            .verify(
                &request.password,
                user.as_ref().map(|user| user.password_hash()),
            )
            .await?;
        let user = user
            .filter(|_| password_matches)
            .ok_or(UseCaseError::Unauthorized)?;
        self.rate_limiter.release(reservation).await?;
        let known_browser =
            known_browser::issue(self.secrets.as_ref(), &email, user.password_hash(), now)?;

        if !user.is_phone_verified() {
            return Ok(SignInResponse {
                data: SignInOutcome::VerificationRequired { user },
                known_browser,
            });
        }
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user.id())
            .await?;
        if two_factor.is_some_and(|two_factor| two_factor.is_enabled()) {
            return Ok(SignInResponse {
                data: SignInOutcome::SecondStepRequired { user },
                known_browser,
            });
        }
        let device = Device::from_user_agent(&request.user_agent);
        let started = self.session_starter.start(&user, device, now).await?;
        Ok(SignInResponse {
            data: SignInOutcome::SignedIn(started),
            known_browser,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryRateLimitRepository, InMemorySessionRepository, InMemoryTwoFactorRepository,
        InMemoryUserRepository,
    };
    use crate::enterprise::entities::UserData;
    use crate::enterprise::value_objects::{Password, Phone};
    use crate::test_support::secrets;

    #[derive(Default)]
    struct CountingHasher(AtomicUsize);

    #[async_trait]
    impl PasswordHasher for CountingHasher {
        async fn hash(&self, _password: &Password) -> Result<String, UseCaseError> {
            Ok("right".into())
        }

        async fn verify(
            &self,
            password: &str,
            stored_hash: Option<&str>,
        ) -> Result<bool, UseCaseError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(stored_hash == Some(password))
        }
    }

    fn use_case(
        phone_verified: bool,
    ) -> (
        SignInUseCase,
        Arc<CountingHasher>,
        Arc<InMemorySessionRepository>,
    ) {
        let now = clock::now();
        let user = User::restore(
            Uuid::now_v7(),
            UserData {
                name: "Pessoa Inventada".into(),
                email: Email::parse("ana@example.com").unwrap(),
                phone: Phone::parse("62900000001").unwrap(),
                password_hash: "right".into(),
                email_verified_at: Some(now),
                phone_verified_at: phone_verified.then_some(now),
            },
        );
        let hasher = Arc::new(CountingHasher::default());
        let sessions = Arc::new(InMemorySessionRepository::default());
        let use_case = SignInUseCase::new(
            Arc::new(InMemoryUserRepository { users: vec![user] }),
            Arc::new(InMemoryTwoFactorRepository::default()),
            hasher.clone(),
            Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            AuthLimits::default(),
            SessionStarter::new(sessions.clone(), secrets()),
            secrets(),
        );
        (use_case, hasher, sessions)
    }

    fn request(email: &str, password: &str) -> SignInRequest {
        SignInRequest {
            email: email.into(),
            password: password.into(),
            ip_subject: "192.0.2.1".into(),
            user_agent: String::new(),
            known_browser: None,
        }
    }

    #[tokio::test]
    async fn known_and_unknown_emails_both_check_a_password() {
        let (use_case, hasher, sessions) = use_case(true);
        for (checks, email) in [(1, "ana@example.com"), (2, "ninguem@example.com")] {
            let refused = use_case.handle(request(email, "wrong")).await;
            assert!(matches!(refused.err(), Some(UseCaseError::Unauthorized)));
            assert_eq!(hasher.0.load(Ordering::Relaxed), checks);
        }
        assert!(sessions.active().is_empty());
    }

    #[tokio::test]
    async fn only_a_user_with_both_channels_verified_gets_a_session() {
        for verified in [true, false] {
            let (use_case, _, sessions) = use_case(verified);
            let response = use_case.handle(request("ana@example.com", "right")).await;
            assert_eq!(
                matches!(response.unwrap().data, SignInOutcome::SignedIn(_)),
                verified
            );
            assert_eq!(sessions.active().len(), usize::from(verified));
        }
    }
}
