use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use super::{PendingContactChange, pending_change};
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::repositories::traits::ContactChangeRepository;
use crate::application::usecases::sign_up::code_delivery::CodeDelivery;
use crate::enterprise::entities::ContactChange;
use crate::enterprise::value_objects::{
    ContactAddress, ContactChannel, Email, Phone, refuse_disposable,
};

pub struct StartContactChangeRequest {
    pub channel: ContactChannel,
    pub address: String,
    pub current_password: String,
    pub ip: String,
}

pub struct StartContactChangeResponse {
    pub data: PendingContactChange,
}

pub struct StartContactChangeUseCase {
    pub contact_change_repository: Arc<dyn ContactChangeRepository>,
    pub current_password: CurrentPasswordCheck,
    pub delivery: Arc<CodeDelivery>,
}

impl StartContactChangeUseCase {
    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
        request: StartContactChangeRequest,
    ) -> Result<StartContactChangeResponse, UseCaseError> {
        let delivery = &self.delivery;
        let address = match request.channel {
            ContactChannel::Email => {
                let email = Email::parse(&request.address)?;
                refuse_disposable(&email)?;
                ContactAddress::Email(email)
            }
            ContactChannel::Phone => ContactAddress::Phone(Phone::parse(&request.address)?),
        };
        let user = delivery
            .user_repository
            .find_by_id(signed_in.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let current = ContactAddress::of(&user, request.channel);
        if current.unique_value() == address.unique_value() {
            return Err(UseCaseError::validation(
                request.channel.as_str(),
                match request.channel {
                    ContactChannel::Email => "Este já é o seu e-mail.",
                    ContactChannel::Phone => "Este já é o seu celular.",
                },
            ));
        }
        self.current_password
            .check(&user, &request.current_password, &request.ip)
            .await?;

        let now = clock::now();
        let reservations = delivery
            .admit(
                &[delivery.limits.codes_per_ip],
                &request.ip,
                [&address],
                now,
            )
            .await?;
        let saved = async {
            let issued = delivery.issue(user.id(), &address)?;
            let change = ContactChange::new(signed_in, address.clone(), now);
            let is_saved = self
                .contact_change_repository
                .save(&change, &issued.code, user.password_hash())
                .await?;
            if is_saved {
                Ok(issued)
            } else {
                Err(CurrentPasswordCheck::wrong())
            }
        }
        .await;
        let (issued, [reservation]) = delivery.release_on_error(reservations, saved).await?;
        delivery.send(issued, &address, reservation, now).await?;
        Ok(StartContactChangeResponse {
            data: pending_change(delivery, signed_in, &address).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::contact_change::scenario::{ChangeScenario, PASSWORD};

    #[tokio::test]
    async fn a_refused_address_or_password_sends_nothing() {
        let scenario = ChangeScenario::new().await;
        let sent = scenario.messages_sent();
        for (channel, address, password, field, message) in [
            (
                "email",
                "ana",
                PASSWORD,
                "email",
                "Informe um e-mail válido",
            ),
            (
                "email",
                "a@mailinator.com",
                PASSWORD,
                "email",
                "temporários",
            ),
            (
                "email",
                "ANA@example.com",
                PASSWORD,
                "email",
                "Este já é o seu e-mail.",
            ),
            ("phone", "6230000000", PASSWORD, "phone", ""),
            (
                "phone",
                "62900000000",
                PASSWORD,
                "phone",
                "Este já é o seu celular.",
            ),
            (
                "email",
                "nova@example.com",
                "errada",
                "current_password",
                "Senha incorreta.",
            ),
            (
                "phone",
                "62900000009",
                "errada",
                "current_password",
                "Senha incorreta.",
            ),
        ] {
            let refused = scenario.start(channel, address, password).await;
            let error = refused.err().unwrap().body().error;
            assert_eq!(error.field.as_deref(), Some(field), "{address}");
            assert!(error.message.contains(message), "{}", error.message);
        }
        assert_eq!(scenario.messages_sent(), sent);
    }

    #[tokio::test]
    async fn wrong_passwords_count_as_failed_sign_ins() {
        let scenario = ChangeScenario::new().await;
        for _ in 0..5 {
            let refused = scenario.start("email", "nova@example.com", "errada").await;
            assert!(matches!(
                refused.err(),
                Some(UseCaseError::Validation { .. })
            ));
        }
        let limited = scenario.start("email", "nova@example.com", PASSWORD).await;
        assert!(matches!(
            limited.err(),
            Some(UseCaseError::RateLimited { .. })
        ));
    }
}
