use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::Verification;
use super::code_delivery::CodeDelivery;
use super::verification::{is_confirmed, load_verification, pending_user};
use crate::application::repositories::traits::Confirmation;
use crate::application::session_starter::{SessionStarter, StartedSession};
use crate::enterprise::entities::CodeState;
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Device};

pub struct ConfirmChannelRequest {
    pub user_id: Uuid,
    pub channel: ContactChannel,
    pub code: String,
    pub user_agent: String,
}

pub struct ConfirmChannelResponse {
    pub data: Verification,
    pub session: Option<StartedSession>,
}

pub struct ConfirmChannelUseCase {
    delivery: Arc<CodeDelivery>,
    session_starter: SessionStarter,
}

impl ConfirmChannelUseCase {
    pub fn new(delivery: Arc<CodeDelivery>, session_starter: SessionStarter) -> Self {
        Self {
            delivery,
            session_starter,
        }
    }

    pub async fn handle(
        &self,
        request: ConfirmChannelRequest,
    ) -> Result<ConfirmChannelResponse, UseCaseError> {
        let delivery = &self.delivery;
        let users = delivery.user_repository.as_ref();
        let sign_ups = delivery.sign_up_repository.as_ref();
        let max_attempts = delivery.max_attempts();
        let now = clock::now();
        let user = pending_user(users, request.user_id).await?;
        if is_confirmed(&user, request.channel) {
            return Err(UseCaseError::Conflict("channel already confirmed".into()));
        }
        let code = sign_ups
            .find_code(user.id(), request.channel)
            .await?
            .ok_or(UseCaseError::CodeExpired)?;
        match code.state(now, max_attempts) {
            CodeState::Usable => {}
            CodeState::NotSent | CodeState::Expired => return Err(UseCaseError::CodeExpired),
            CodeState::Blocked => return Err(UseCaseError::CodeBlocked),
            CodeState::Consumed => return Err(UseCaseError::CodeInvalid),
        }
        let attempts = sign_ups
            .count_attempt(code.id(), max_attempts)
            .await?
            .ok_or(UseCaseError::CodeBlocked)?;
        let address = ContactAddress::of(&user, request.channel);
        let confirmation = if delivery.matches(&code, &address, &request.code) {
            sign_ups.confirm(&code, &address, now).await?
        } else {
            Confirmation::Refused
        };
        let is_completed = match confirmation {
            Confirmation::Confirmed { is_completed } => is_completed,
            Confirmation::InUse => {
                return Err(UseCaseError::validation(
                    "phone",
                    "Este celular já está em uso em outro cadastro.",
                ));
            }
            Confirmation::Refused if attempts >= max_attempts => {
                return Err(UseCaseError::CodeBlocked);
            }
            Confirmation::Refused => return Err(UseCaseError::CodeInvalid),
        };
        let now = clock::now();
        let data = Verification {
            is_completed,
            ..load_verification(users, sign_ups, user.id(), now, max_attempts).await?
        };
        let session = if is_completed {
            let verified = users
                .find_by_id(user.id())
                .await?
                .ok_or(UseCaseError::Unauthorized)?;
            let device = Device::from_user_agent(&request.user_agent);
            Some(self.session_starter.start(&verified, device, now).await?)
        } else {
            None
        };
        Ok(ConfirmChannelResponse { data, session })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::usecases::sign_up::ChannelState;
    use crate::application::usecases::sign_up::register::RegisterSignUpRequest;
    use crate::application::usecases::sign_up::scenario::{Scenario, request, wrong};

    #[tokio::test]
    async fn both_codes_complete_the_sign_up_and_each_works_once() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let email_code = scenario.last_code("email");
        let phone_code = scenario.last_code("phone");

        let half = scenario
            .confirm(user_id, "email", &email_code)
            .await
            .unwrap();
        assert_eq!(half.email.state, ChannelState::Confirmed);
        assert_eq!(half.phone.state, ChannelState::CodeSent);
        assert!(!half.is_completed);
        assert!(scenario.sessions.active().is_empty());
        assert!(
            scenario
                .confirm(user_id, "email", &email_code)
                .await
                .is_err()
        );

        let done = scenario
            .confirm(user_id, "phone", &phone_code)
            .await
            .unwrap();
        assert!(done.is_completed);
        let sessions = scenario.sessions.active();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].user_id(), user_id);
    }

    #[tokio::test]
    async fn the_fifth_wrong_attempt_kills_the_code() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let code = scenario.last_code("email");
        let try_code = async |typed: &str| {
            let error = scenario.confirm(user_id, "email", typed).await.err();
            error.unwrap().body().error.code
        };

        for _ in 0..4 {
            assert_eq!(try_code(&wrong(&code)).await, "code_invalid");
        }
        assert_eq!(try_code(&wrong(&code)).await, "code_blocked");
        assert_eq!(try_code(&code).await, "code_blocked");
        assert_eq!(
            scenario.verification(user_id).await.email.state,
            ChannelState::CodeBlocked
        );
    }

    #[tokio::test]
    async fn a_code_expires() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let code = scenario.last_code("email");
        let repository = &scenario.delivery.sign_up_repository;
        let stored = repository
            .find_code(user_id, ContactChannel::Email)
            .await
            .unwrap()
            .unwrap();
        let lifetime = stored.expires_at().unwrap() - clock::now();
        assert!(lifetime > Duration::minutes(9) && lifetime <= Duration::minutes(10));
        repository
            .mark_sent(stored.id(), clock::now(), clock::now())
            .await
            .unwrap();

        assert!(matches!(
            scenario.confirm(user_id, "email", &code).await.err(),
            Some(UseCaseError::CodeExpired)
        ));
        assert_eq!(
            scenario.verification(user_id).await.email.state,
            ChannelState::CodeExpired
        );
    }

    #[tokio::test]
    async fn a_code_hash_is_bound_to_its_own_id_and_address() {
        let scenario = Scenario::new();
        let delivery = &scenario.delivery;
        let user_id = Uuid::now_v7();
        let phone = |value| {
            ContactAddress::Phone(crate::enterprise::value_objects::Phone::parse(value).unwrap())
        };
        let address = phone("62900000000");
        let (issued, plain) = delivery.issue(user_id, &address).unwrap().into_parts();
        let moved = crate::enterprise::entities::VerificationCode::new(
            Uuid::now_v7(),
            user_id,
            ContactChannel::Phone,
            issued.code_hash().to_string(),
        );

        assert!(delivery.matches(&issued, &address, &plain));
        assert!(!delivery.matches(&moved, &address, &plain));
        assert!(!delivery.matches(&issued, &phone("62900000001"), &plain));
    }

    #[tokio::test]
    async fn a_phone_in_use_is_told_only_after_the_right_code() {
        let scenario = Scenario::without_interval();
        let first = scenario.register(request()).await.unwrap().user_id;
        for channel in ["email", "phone"] {
            let code = scenario.last_code(channel);
            scenario.confirm(first, channel, &code).await.unwrap();
        }
        let second = scenario
            .register(RegisterSignUpRequest {
                email: "bia@example.com".into(),
                ..request()
            })
            .await
            .unwrap();
        assert_eq!(second.data.phone.state, ChannelState::CodeSent);
        let code = scenario.last_code("phone");

        let invalid = scenario
            .confirm(second.user_id, "phone", &wrong(&code))
            .await;
        let in_use = scenario.confirm(second.user_id, "phone", &code).await;

        assert!(matches!(invalid.err(), Some(UseCaseError::CodeInvalid)));
        assert_eq!(
            in_use.err().unwrap().body().error.message,
            "Este celular já está em uso em outro cadastro."
        );
        assert_eq!(
            scenario.verification(second.user_id).await.phone.state,
            ChannelState::InUse
        );
        assert!(
            scenario
                .change_phone(second.user_id, "62900000009")
                .await
                .is_ok()
        );
    }
}
