use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use super::RECOVERY_TOKEN;
use crate::application::known_browser;
use crate::application::ports::{PasswordHasher, Secrets};
use crate::application::repositories::traits::{NewPassword, PasswordRepository, UserRepository};
use crate::enterprise::entities::{Notice, NoticeKind, PersonEvent, PersonEventKind};
use crate::enterprise::value_objects::Password;

const INVALID_LINK: UseCaseError = UseCaseError::NotFound("password recovery");

pub struct ResetPasswordRequest {
    pub token: String,
    pub password: String,
}

pub struct ResetPasswordResponse {
    pub known_browser: String,
}

pub struct ResetPasswordUseCase {
    pub user_repository: Arc<dyn UserRepository>,
    pub password_repository: Arc<dyn PasswordRepository>,
    pub password_hasher: Arc<dyn PasswordHasher>,
    pub secrets: Arc<dyn Secrets>,
}

impl ResetPasswordUseCase {
    pub async fn handle(
        &self,
        request: ResetPasswordRequest,
    ) -> Result<ResetPasswordResponse, UseCaseError> {
        let token_hash = self.secrets.hash(RECOVERY_TOKEN, &request.token);
        let user_id = self
            .password_repository
            .find_recovering_user(&token_hash, clock::now())
            .await?
            .filter(|user_id| {
                let owner = request.token.split_once('.').map(|(owner, _)| owner);
                owner == Some(user_id.simple().to_string().as_str())
            })
            .ok_or(INVALID_LINK)?;
        let user = self
            .user_repository
            .find_by_id(user_id)
            .await?
            .ok_or(INVALID_LINK)?;
        let password = Password::new(request.password)?;
        let password_hash = self.password_hasher.hash(&password).await?;
        let now = clock::now();
        // The link arrived in the e-mail of this person.
        let known_browser =
            known_browser::issue(self.secrets.as_ref(), user.email(), &password_hash, now)?;
        let event = PersonEvent::new(PersonEventKind::PasswordRecovered, user_id, None, now);
        let was_reset = self
            .password_repository
            .reset(
                &NewPassword {
                    user_id,
                    password_hash: &password_hash,
                    event: &event,
                    notice: &Notice::new(&user, NoticeKind::PasswordChanged, now),
                    now,
                },
                &token_hash,
            )
            .await?;
        if !was_reset {
            return Err(INVALID_LINK);
        }
        Ok(ResetPasswordResponse { known_browser })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::ports::fakes::FakePasswordHasher;
    use crate::application::repositories::fakes::{
        InMemoryPasswordRepository, InMemoryUserRepository, ReplacedPassword,
    };
    use crate::enterprise::entities::PasswordRecovery;
    use crate::test_support::{secrets, verified_user};

    #[tokio::test]
    async fn a_link_works_once_survives_a_weak_password_and_expires() {
        let passwords = Arc::new(InMemoryPasswordRepository::default());
        let user = verified_user("ana@example.com");
        let use_case = ResetPasswordUseCase {
            user_repository: Arc::new(InMemoryUserRepository {
                users: vec![user.clone()],
            }),
            password_repository: passwords.clone(),
            password_hasher: Arc::new(FakePasswordHasher),
            secrets: secrets(),
        };
        let link = |secret: &str| format!("{}.{secret}", user.id().simple());
        let save = async |token: &str, age: Duration| {
            let hash = secrets().hash(RECOVERY_TOKEN, token);
            let recovery = PasswordRecovery::new(&user, hash, clock::now() - age);
            passwords.save_recovery(&recovery).await.unwrap();
        };
        let reset = async |token: &str, password: &str| {
            let request = ResetPasswordRequest {
                token: token.into(),
                password: password.into(),
            };
            let result = use_case.handle(request).await;
            result.map(|_| ()).map_err(|error| error.status().as_u16())
        };

        let of_another_user = format!("{}.good", uuid::Uuid::now_v7().simple());
        for token in [of_another_user.as_str(), "good"] {
            save(token, Duration::ZERO).await;
            assert_eq!(reset(token, "outrasenha2?").await, Err(404));
        }
        save(&link("expired"), PasswordRecovery::LIFETIME).await;
        assert_eq!(reset(&link("expired"), "outrasenha2?").await, Err(404));
        let good = link("good");
        save(&good, PasswordRecovery::LIFETIME - Duration::MINUTE).await;
        assert_eq!(reset(&link("other"), "fraca").await, Err(404));
        assert_eq!(reset(&good, "fraca").await, Err(422));
        assert_eq!(reset(&good, "outrasenha2?").await, Ok(()));
        assert_eq!(reset(&good, "outrasenha3?").await, Err(404));

        assert_eq!(
            passwords.stored().replaced,
            [ReplacedPassword {
                user_id: user.id(),
                password_hash: "fake:outrasenha2?".into(),
                kept_session_id: None,
            }]
        );
        assert_eq!(passwords.stored().notices.len(), 1);
        let events = &passwords.stored().events;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, PersonEventKind::PasswordRecovered);
        assert_eq!(events[0].session_id, None);
    }
}
