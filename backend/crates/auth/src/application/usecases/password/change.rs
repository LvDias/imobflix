use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::current_password::CurrentPasswordCheck;
use crate::application::known_browser;
use crate::application::ports::{PasswordHasher, Secrets};
use crate::application::repositories::traits::{NewPassword, PasswordRepository, UserRepository};
use crate::enterprise::entities::{Notice, NoticeKind, PersonEvent, PersonEventKind};
use crate::enterprise::value_objects::Password;

pub struct ChangePasswordRequest {
    pub current_password: String,
    pub password: String,
    pub ip_subject: String,
}

pub struct ChangePasswordResponse {
    pub known_browser: String,
}

pub struct ChangePasswordUseCase {
    pub user_repository: Arc<dyn UserRepository>,
    pub password_repository: Arc<dyn PasswordRepository>,
    pub password_hasher: Arc<dyn PasswordHasher>,
    pub current_password: CurrentPasswordCheck,
    pub secrets: Arc<dyn Secrets>,
}

impl ChangePasswordUseCase {
    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
        request: ChangePasswordRequest,
    ) -> Result<ChangePasswordResponse, UseCaseError> {
        let password = Password::new(request.password)?;
        let user = self
            .user_repository
            .find_by_id(signed_in.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        self.current_password
            .check(&user, &request.current_password, &request.ip_subject)
            .await?;
        let password_hash = self.password_hasher.hash(&password).await?;
        let now = clock::now();
        let known_browser =
            known_browser::issue(self.secrets.as_ref(), user.email(), &password_hash, now)?;
        let event = PersonEvent::by(signed_in, PersonEventKind::PasswordChanged, now);
        let changed = self
            .password_repository
            .change(
                &NewPassword {
                    user_id: user.id(),
                    password_hash: &password_hash,
                    event: &event,
                    notice: &Notice::new(&user, NoticeKind::PasswordChanged, now),
                    now,
                },
                user.password_hash(),
                signed_in.session_id,
            )
            .await?;
        if !changed {
            return Err(CurrentPasswordCheck::wrong());
        }
        Ok(ChangePasswordResponse { known_browser })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::limits::AuthLimits;
    use crate::application::ports::fakes::FakePasswordHasher;
    use crate::application::rate_limiter::RateLimiter;
    use crate::application::repositories::fakes::{
        InMemoryPasswordRepository, InMemoryRateLimitRepository, InMemoryUserRepository,
        ReplacedPassword,
    };
    use crate::test_support::{secrets, verified_user};

    fn request(current_password: &str, password: &str) -> ChangePasswordRequest {
        ChangePasswordRequest {
            current_password: current_password.into(),
            password: password.into(),
            ip_subject: "192.0.2.1".into(),
        }
    }

    fn use_case() -> (
        ChangePasswordUseCase,
        Arc<InMemoryPasswordRepository>,
        SignedInUser,
    ) {
        let user = verified_user("ana@example.com");
        let signed_in = SignedInUser {
            user_id: user.id(),
            session_id: Uuid::now_v7(),
        };
        let passwords = Arc::new(InMemoryPasswordRepository::default());
        let use_case = ChangePasswordUseCase {
            user_repository: Arc::new(InMemoryUserRepository { users: vec![user] }),
            password_repository: passwords.clone(),
            password_hasher: Arc::new(FakePasswordHasher),
            current_password: CurrentPasswordCheck::new(
                Arc::new(FakePasswordHasher),
                Arc::new(RateLimiter::new(
                    Arc::new(InMemoryRateLimitRepository::default()),
                    secrets(),
                )),
                AuthLimits::default(),
            ),
            secrets: secrets(),
        };
        (use_case, passwords, signed_in)
    }

    #[tokio::test]
    async fn the_right_password_changes_it_and_keeps_only_the_current_session() {
        let (use_case, passwords, signed_in) = use_case();

        use_case
            .handle(&signed_in, request("senhalonga1!", "outrasenha2?"))
            .await
            .unwrap();

        assert_eq!(
            passwords.stored().replaced,
            [ReplacedPassword {
                user_id: signed_in.user_id,
                password_hash: "fake:outrasenha2?".into(),
                kept_session_id: Some(signed_in.session_id),
            }]
        );
        let notices = passwords.stored().notices.clone();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, NoticeKind::PasswordChanged);
        assert_eq!(notices[0].recipient, "ana@example.com");
        let events = &passwords.stored().events;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, PersonEventKind::PasswordChanged);
        assert_eq!(events[0].session_id, Some(signed_in.session_id));
    }

    #[tokio::test]
    async fn a_wrong_or_weak_password_changes_nothing_and_names_its_field() {
        let (use_case, passwords, signed_in) = use_case();

        for (current, new, expected) in [
            ("errada1!errada", "outrasenha2?", "current_password"),
            ("", "outrasenha2?", "current_password"),
            ("senhalonga1!", "outrasenha2", "password"),
        ] {
            let refused = use_case.handle(&signed_in, request(current, new)).await;
            let error = refused.err().unwrap();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(expected));
        }
        assert!(passwords.stored().replaced.is_empty());
        assert!(passwords.stored().notices.is_empty());
    }
}
