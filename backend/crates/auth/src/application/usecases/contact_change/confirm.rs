use std::sync::Arc;

use shared_kernel::{Actor, AuditChanges, AuditEntry, SignedInUser, UseCaseError, clock};

use super::{ChangedContact, open_change};
use crate::application::repositories::traits::{ContactChangeOutcome, ContactChangeRepository};
use crate::application::usecases::sign_up::code_delivery::{CheckedCode, CodeDelivery};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Email, Phone};

pub struct ConfirmContactChangeRequest {
    pub channel: ContactChannel,
    pub code: String,
}

pub struct Contacts {
    pub email: Email,
    pub phone: Phone,
}

pub struct ConfirmContactChangeResponse {
    pub data: Contacts,
    pub changed: ChangedContact,
}

pub struct ConfirmContactChangeUseCase {
    pub contact_change_repository: Arc<dyn ContactChangeRepository>,
    pub delivery: Arc<CodeDelivery>,
}

impl ConfirmContactChangeUseCase {
    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
        actor: Option<&Actor>,
        request: ConfirmContactChangeRequest,
    ) -> Result<ConfirmContactChangeResponse, UseCaseError> {
        let channel = request.channel;
        let now = clock::now();
        let previous = self
            .delivery
            .user_repository
            .find_by_id(signed_in.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let change = open_change(
            self.contact_change_repository.as_ref(),
            signed_in,
            channel,
            now,
        )
        .await?;
        let CheckedCode { code, refusal } = self
            .delivery
            .check(change.user_id(), change.address(), &request.code, now)
            .await?;
        let event = actor
            .map(|actor| {
                AuditEntry::new(
                    actor,
                    "updated",
                    "user",
                    change.user_id(),
                    AuditChanges::new().masked(channel.as_str(), change.address().as_typed()),
                )
                .into_event(actor.workspace_id())
            })
            .transpose()?;
        match self
            .contact_change_repository
            .apply(&change, &code, event.as_ref(), now)
            .await?
        {
            ContactChangeOutcome::Changed => {}
            ContactChangeOutcome::InUse => {
                return Err(UseCaseError::validation(
                    "phone",
                    "Este celular já está em uso em outro cadastro. Use outro número.",
                ));
            }
            ContactChangeOutcome::Refused => return Err(refusal),
        }
        let mut data = Contacts {
            email: previous.email().clone(),
            phone: previous.phone().clone(),
        };
        match change.address() {
            ContactAddress::Email(email) => data.email = email.clone(),
            ContactAddress::Phone(phone) => data.phone = phone.clone(),
        }
        Ok(ConfirmContactChangeResponse {
            data,
            changed: ChangedContact {
                channel,
                notified_email: previous.email().clone(),
                at: now,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::contact_change::scenario::{ChangeScenario, PASSWORD};
    use crate::application::usecases::sign_up::scenario::wrong;

    #[tokio::test]
    async fn the_current_address_stays_until_the_right_code_and_is_the_one_notified() {
        let mut scenario = ChangeScenario::new().await;
        let user_id = scenario.signed_in.user_id;
        scenario.actor = Some(Actor::new(user_id, Uuid::now_v7(), vec![], Channel::Web));
        for (channel, address, notified) in [
            ("email", "nova@example.com", "Ana@Example.com"),
            ("phone", "62900000009", "nova@example.com"),
        ] {
            scenario.start(channel, address, PASSWORD).await.unwrap();
            let before = scenario.user().await;
            let code = scenario.last_code(channel);
            assert!(scenario.confirm(channel, &wrong(&code)).await.is_err());
            assert_eq!(scenario.user().await.email(), before.email());
            assert_eq!(scenario.user().await.phone(), before.phone());

            let response = scenario.confirm(channel, &code).await.unwrap();
            assert_eq!(response.changed.notified_email.address(), notified);
            assert!(scenario.confirm(channel, &code).await.is_err());
        }
        let user = scenario.user().await;
        assert_eq!(user.email().address(), "nova@example.com");
        assert_eq!(user.phone().as_e164(), "+5562900000009");
        let audits = scenario.sign_up.repository.audits();
        assert_eq!(audits.len(), 2);
        for (audit, channel, masked) in [
            (&audits[0], "email", "••••@•••••••.•om"),
            (&audits[1], "phone", "+•••••••••••09"),
        ] {
            assert_eq!(audit.payload["action"], "updated");
            assert_eq!(audit.payload["changes"][channel], masked);
        }
    }

    #[tokio::test]
    async fn the_fifth_wrong_attempt_kills_the_code() {
        let scenario = ChangeScenario::new().await;
        scenario
            .start("email", "nova@example.com", PASSWORD)
            .await
            .unwrap();
        let code = scenario.last_code("email");
        for expected in ["code_invalid"; 4].into_iter().chain(["code_blocked"]) {
            let error = scenario.confirm("email", &wrong(&code)).await.err();
            assert_eq!(error.unwrap().body().error.code, expected);
        }
        assert!(matches!(
            scenario.confirm("email", &code).await.err(),
            Some(UseCaseError::CodeBlocked)
        ));
    }

    #[tokio::test]
    async fn another_session_cannot_confirm() {
        let mut scenario = ChangeScenario::new().await;
        scenario
            .start("email", "nova@example.com", PASSWORD)
            .await
            .unwrap();
        let code = scenario.last_code("email");
        scenario.signed_in.session_id = Uuid::now_v7();

        assert!(matches!(
            scenario.confirm("email", &code).await.err(),
            Some(UseCaseError::NotFound("contact_change"))
        ));
    }
}
