use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use super::{PendingContactChange, open_change, pending_change};
use crate::application::repositories::traits::ContactChangeRepository;
use crate::application::usecases::sign_up::code_delivery::CodeDelivery;
use crate::enterprise::value_objects::ContactChannel;

pub struct ResendContactCodeRequest {
    pub channel: ContactChannel,
    pub ip: String,
}

pub struct ResendContactCodeResponse {
    pub data: PendingContactChange,
}

pub struct ResendContactCodeUseCase {
    pub contact_change_repository: Arc<dyn ContactChangeRepository>,
    pub delivery: Arc<CodeDelivery>,
}

impl ResendContactCodeUseCase {
    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
        request: ResendContactCodeRequest,
    ) -> Result<ResendContactCodeResponse, UseCaseError> {
        let delivery = &self.delivery;
        let now = clock::now();
        let change = open_change(
            self.contact_change_repository.as_ref(),
            signed_in,
            request.channel,
            now,
        )
        .await?;
        let address = change.address();
        let reservations = delivery
            .admit(&[delivery.limits.codes_per_ip], &request.ip, [address], now)
            .await?;
        let replaced = async {
            let issued = delivery.issue(change.user_id(), address)?;
            delivery
                .sign_up_repository
                .replace_code(&issued.code, now)
                .await?;
            Ok(issued)
        }
        .await;
        let (issued, [reservation]) = delivery.release_on_error(reservations, replaced).await?;
        delivery.send(issued, address, reservation, now).await?;
        Ok(ResendContactCodeResponse {
            data: pending_change(delivery, signed_in, address).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::contact_change::scenario::{ChangeScenario, PASSWORD};

    #[tokio::test]
    async fn a_new_code_kills_the_previous_one_and_needs_an_open_change() {
        let scenario = ChangeScenario::new().await;
        assert!(matches!(
            scenario.resend("phone").await.err(),
            Some(UseCaseError::NotFound("contact_change"))
        ));
        let pending = scenario
            .start("phone", "62900000009", PASSWORD)
            .await
            .unwrap();
        assert_eq!(pending.address, "+5562900000009");
        assert!(pending.code_expires_at.is_some());
        let old = scenario.last_code("phone");
        scenario.resend("phone").await.unwrap();

        assert!(matches!(
            scenario.confirm("phone", &old).await.err(),
            Some(UseCaseError::CodeInvalid)
        ));
        let new = scenario.last_code("phone");
        assert!(scenario.confirm("phone", &new).await.is_ok());
    }

    #[tokio::test]
    async fn a_refused_send_can_be_asked_again_at_once() {
        let scenario = ChangeScenario::with_interval().await;
        scenario.sign_up.whatsapp.refuse(true);
        let refused = scenario.start("phone", "62900000009", PASSWORD).await;
        assert!(matches!(
            refused.err(),
            Some(UseCaseError::ExternalService(_))
        ));
        scenario.sign_up.whatsapp.refuse(false);

        assert!(scenario.resend("phone").await.unwrap().resend_at.is_some());
        assert!(matches!(
            scenario.resend("phone").await.err(),
            Some(UseCaseError::RateLimited { .. })
        ));
    }
}
