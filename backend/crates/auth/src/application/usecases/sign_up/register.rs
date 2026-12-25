use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::Verification;
use super::code_delivery::CodeDelivery;
use super::verification::load_verification;
use crate::application::ports::PasswordHasher;
use crate::application::usecases::invitation::InvitationToken;
use crate::application::usecases::invitation::open::{
    OpenInvitationRequest, OpenInvitationUseCase,
};
use crate::enterprise::entities::{SignUp, SignUpData, TermsSchedule};
use crate::enterprise::value_objects::{ContactAddress, Email, Password};

pub struct RegisterSignUpRequest {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub password: String,
    pub terms: bool,
    pub terms_version: String,
    pub marketing_consent: bool,
    pub marketing_consent_version: String,
    pub ip: String,
    pub invitation: Option<InvitationToken>,
}

pub struct RegisterSignUpResponse {
    pub user_id: Uuid,
    pub data: Verification,
}

pub struct RegisterSignUpUseCase {
    delivery: Arc<CodeDelivery>,
    password_hasher: Arc<dyn PasswordHasher>,
    only_invited: Option<OpenInvitationUseCase>,
    terms: TermsSchedule,
}

impl RegisterSignUpUseCase {
    pub fn new(
        delivery: Arc<CodeDelivery>,
        password_hasher: Arc<dyn PasswordHasher>,
        terms: TermsSchedule,
    ) -> Self {
        Self {
            delivery,
            password_hasher,
            terms,
            only_invited: None,
        }
    }

    pub fn only_invited(self, invitations: OpenInvitationUseCase) -> Self {
        Self {
            only_invited: Some(invitations),
            ..self
        }
    }

    pub async fn handle(
        &self,
        request: RegisterSignUpRequest,
    ) -> Result<RegisterSignUpResponse, UseCaseError> {
        let delivery = &self.delivery;
        let now = clock::now();
        let invited = match &self.only_invited {
            Some(invitations) => Some(invited_email(invitations, request.invitation).await?),
            None => None,
        };
        let sign_up = SignUp::new(
            SignUpData {
                name: &request.name,
                email: &request.email,
                phone: &request.phone,
                terms: request.terms,
                terms_version: &request.terms_version,
                marketing_consent: request.marketing_consent,
                marketing_consent_version: &request.marketing_consent_version,
            },
            self.terms.in_force(clock::business_date(now)),
            now,
        )?;
        if invited.is_some_and(|email| email.normalized() != sign_up.email().normalized()) {
            return Err(UseCaseError::validation(
                "email",
                "Use o e-mail que recebeu o convite.",
            ));
        }
        let password = Password::new(request.password)?;
        let email = ContactAddress::Email(sign_up.email().clone());
        let phone = ContactAddress::Phone(sign_up.phone().clone());
        let limits = &delivery.limits;
        let reservations = delivery
            .admit(
                &[
                    limits.sign_ups_per_ip,
                    limits.codes_per_ip,
                    limits.codes_per_ip,
                ],
                &request.ip,
                [&email, &phone],
                now,
            )
            .await?;

        let created = async {
            let password_hash = self.password_hasher.hash(&password).await?;
            let email_code = delivery.issue(sign_up.id(), &email)?;
            let phone_code = delivery.issue(sign_up.id(), &phone)?;
            delivery
                .sign_up_repository
                .create(
                    &sign_up,
                    &password_hash,
                    &[&email_code.code, &phone_code.code],
                )
                .await?;
            Ok((email_code, phone_code))
        }
        .await;
        let ((email_code, phone_code), [email_reservation, phone_reservation]) =
            delivery.release_on_error(reservations, created).await?;

        for (code, address, reservation) in [
            (email_code, &email, email_reservation),
            (phone_code, &phone, phone_reservation),
        ] {
            match delivery.send(code, address, reservation, now).await {
                Ok(()) | Err(UseCaseError::SendingUnavailable { .. }) => {}
                Err(UseCaseError::ExternalService(detail)) => {
                    tracing::warn!(error = %detail, "a sign-up code was not sent");
                }
                Err(error) => return Err(error),
            }
        }
        Ok(RegisterSignUpResponse {
            user_id: sign_up.id(),
            data: load_verification(
                delivery.user_repository.as_ref(),
                delivery.sign_up_repository.as_ref(),
                sign_up.id(),
                clock::now(),
                delivery.max_attempts(),
            )
            .await?,
        })
    }
}

async fn invited_email(
    invitations: &OpenInvitationUseCase,
    token: Option<InvitationToken>,
) -> Result<Email, UseCaseError> {
    let token = token.ok_or(UseCaseError::SignUpClosed)?;
    let request = OpenInvitationRequest {
        token,
        user_id: None,
    };
    match invitations.handle(request).await {
        Ok(opened) => Ok(opened.data.invitation.email().clone()),
        Err(UseCaseError::NotFound(_)) => Err(UseCaseError::SignUpClosed),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::sign_up::ChannelState;
    use crate::application::usecases::sign_up::scenario::{Scenario, request};

    #[tokio::test]
    async fn each_channel_receives_its_own_code_and_the_step_opens() {
        let scenario = Scenario::new();
        let response = scenario.register(request()).await.unwrap();

        assert!(!scenario.email.sent()[0].takes_replies);
        let (to, phone_code) = scenario.whatsapp.sent().remove(0);
        assert_eq!(to, "+5562900000000");
        assert_eq!(scenario.email.sent()[0].to, "Ana@Example.com");
        let sent = scenario.email.sent();
        let text = &sent[0].text;
        assert!(!text.contains(&phone_code));
        assert!(text.ends_with("\n\nDúvidas? Escreva para suporte@example.com.\n"));
        assert_eq!(response.data.email.state, ChannelState::CodeSent);
        assert_eq!(response.data.email.address, "Ana@Example.com");
        assert_eq!(response.data.phone.state, ChannelState::CodeSent);
        assert!(response.data.phone.resend_at.is_some());
        assert!(!response.data.is_completed);
    }

    #[tokio::test]
    async fn a_failed_send_still_opens_the_step_and_can_be_sent_again_at_once() {
        let scenario = Scenario::new();
        scenario.whatsapp.refuse(true);
        let response = scenario.register(request()).await.unwrap();

        assert_eq!(response.data.email.state, ChannelState::CodeSent);
        assert_eq!(response.data.phone.state, ChannelState::SendFailed);
        assert_eq!(response.data.phone.resend_at, None);

        scenario.whatsapp.refuse(false);
        let verification = scenario.resend(response.user_id, "phone").await.unwrap();
        assert_eq!(verification.phone.state, ChannelState::CodeSent);
    }

    #[tokio::test]
    async fn an_invalid_password_is_refused_before_anything_is_sent() {
        let scenario = Scenario::new();
        let error = scenario
            .register(RegisterSignUpRequest {
                password: "senhalonga1".into(),
                ..request()
            })
            .await
            .err()
            .unwrap();

        assert_eq!(error.body().error.field.as_deref(), Some("password"));
        assert!(scenario.email.sent().is_empty());
    }

    #[tokio::test]
    async fn an_ip_starts_at_most_ten_sign_ups_per_day() {
        let scenario = Scenario::new();
        let attempt = async |index: usize| {
            scenario
                .register(RegisterSignUpRequest {
                    email: format!("ana{index}@example.com"),
                    phone: format!("629000000{index:02}"),
                    ..request()
                })
                .await
        };
        for index in 0..10 {
            assert!(attempt(index).await.is_ok(), "{index}");
        }
        assert!(matches!(
            attempt(10).await.err(),
            Some(UseCaseError::DailyLimitReached { .. })
        ));
    }
}
