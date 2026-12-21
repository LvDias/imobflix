use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::Verification;
use super::code_delivery::CodeDelivery;
use super::verification::{is_confirmed, load_verification, pending_user};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Phone};

pub struct ChangeSignUpPhoneRequest {
    pub user_id: Uuid,
    pub phone: String,
    pub ip: String,
}

pub struct ChangeSignUpPhoneResponse {
    pub data: Verification,
}

pub struct ChangeSignUpPhoneUseCase {
    delivery: Arc<CodeDelivery>,
}

impl ChangeSignUpPhoneUseCase {
    pub fn new(delivery: Arc<CodeDelivery>) -> Self {
        Self { delivery }
    }

    pub async fn handle(
        &self,
        request: ChangeSignUpPhoneRequest,
    ) -> Result<ChangeSignUpPhoneResponse, UseCaseError> {
        let delivery = &self.delivery;
        let users = delivery.user_repository.as_ref();
        let already_confirmed = || UseCaseError::Conflict("phone already confirmed".into());
        let user = pending_user(users, request.user_id).await?;
        let phone = Phone::parse(&request.phone)?;
        if is_confirmed(&user, ContactChannel::Phone) {
            return Err(already_confirmed());
        }
        let now = clock::now();
        let address = ContactAddress::Phone(phone.clone());
        let reservations = delivery
            .admit(
                &[delivery.limits.codes_per_ip],
                &request.ip,
                [&address],
                now,
            )
            .await?;
        let replaced = async {
            let issued = delivery.issue(user.id(), &address)?;
            let is_replaced = delivery
                .sign_up_repository
                .replace_phone(&phone, &issued.code, now)
                .await?;
            if is_replaced {
                Ok(issued)
            } else {
                Err(already_confirmed())
            }
        }
        .await;
        let (issued, [reservation]) = delivery.release_on_error(reservations, replaced).await?;
        delivery.send(issued, &address, reservation, now).await?;
        Ok(ChangeSignUpPhoneResponse {
            data: load_verification(
                users,
                delivery.sign_up_repository.as_ref(),
                user.id(),
                clock::now(),
                delivery.max_attempts(),
            )
            .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::sign_up::ChannelState;
    use crate::application::usecases::sign_up::scenario::{Scenario, request};

    #[tokio::test]
    async fn another_number_kills_the_old_code_and_keeps_the_email_confirmed() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let email_code = scenario.last_code("email");
        scenario
            .confirm(user_id, "email", &email_code)
            .await
            .unwrap();
        let old = scenario.last_code("phone");

        let verification = scenario
            .change_phone(user_id, "(62) 90000-0001")
            .await
            .unwrap();

        assert_eq!(verification.email.state, ChannelState::Confirmed);
        assert_eq!(verification.phone.state, ChannelState::CodeSent);
        assert_eq!(verification.phone.address, "+5562900000001");
        assert!(scenario.confirm(user_id, "phone", &old).await.is_err());
        let new = scenario.last_code("phone");
        let done = scenario.confirm(user_id, "phone", &new).await.unwrap();
        assert!(done.is_completed);
    }

    #[tokio::test]
    async fn the_new_number_follows_the_same_validation_and_limits() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;

        let invalid = scenario.change_phone(user_id, "6230000000").await;
        let too_soon = scenario.change_phone(user_id, "62900000000").await;

        assert_eq!(
            invalid.err().unwrap().body().error.field.as_deref(),
            Some("phone")
        );
        assert!(matches!(
            too_soon.err(),
            Some(UseCaseError::RateLimited { .. })
        ));
    }

    #[tokio::test]
    async fn a_confirmed_phone_is_not_replaced() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let code = scenario.last_code("phone");
        scenario.confirm(user_id, "phone", &code).await.unwrap();

        assert!(matches!(
            scenario.change_phone(user_id, "62900000001").await.err(),
            Some(UseCaseError::Conflict(_))
        ));
    }
}
