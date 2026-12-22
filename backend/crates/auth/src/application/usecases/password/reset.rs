use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use super::{ChangedPassword, RECOVERY_TOKEN, password_event};
use crate::application::ports::{PasswordHasher, Secrets};
use crate::application::repositories::traits::{
    MembershipRepository, NewPassword, PasswordRepository, UserRepository,
};
use crate::enterprise::value_objects::Password;

const INVALID_LINK: UseCaseError = UseCaseError::NotFound("password recovery");

pub struct ResetPasswordRequest {
    pub token: String,
    pub password: String,
}

pub struct ResetPasswordResponse {
    pub data: ChangedPassword,
}

pub struct ResetPasswordUseCase {
    pub user_repository: Arc<dyn UserRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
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
        let event =
            password_event(self.membership_repository.as_ref(), user_id, "recovery").await?;
        let now = clock::now();
        let was_reset = self
            .password_repository
            .reset(
                &NewPassword {
                    user_id,
                    password_hash: &password_hash,
                    event: event.as_ref(),
                    now,
                },
                &token_hash,
            )
            .await?;
        if !was_reset {
            return Err(INVALID_LINK);
        }
        Ok(ResetPasswordResponse {
            data: ChangedPassword {
                email: user.email().clone(),
                at: now,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::ports::fakes::FakePasswordHasher;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemoryPasswordRepository, InMemoryUserRepository,
        ReplacedPassword,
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
            membership_repository: Arc::new(InMemoryMembershipRepository {
                members: Vec::new(),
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
    }
}
