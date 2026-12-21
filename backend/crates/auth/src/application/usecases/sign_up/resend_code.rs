use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::Verification;
use super::code_delivery::CodeDelivery;
use super::verification::{is_confirmed, load_verification, pending_user};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel};

pub struct ResendCodeRequest {
    pub user_id: Uuid,
    pub channel: ContactChannel,
    pub ip: String,
}

pub struct ResendCodeResponse {
    pub data: Verification,
}

pub struct ResendCodeUseCase {
    delivery: Arc<CodeDelivery>,
}

impl ResendCodeUseCase {
    pub fn new(delivery: Arc<CodeDelivery>) -> Self {
        Self { delivery }
    }

    pub async fn handle(
        &self,
        request: ResendCodeRequest,
    ) -> Result<ResendCodeResponse, UseCaseError> {
        let delivery = &self.delivery;
        let users = delivery.user_repository.as_ref();
        let user = pending_user(users, request.user_id).await?;
        if is_confirmed(&user, request.channel) {
            return Err(UseCaseError::Conflict("channel already confirmed".into()));
        }
        let now = clock::now();
        let address = ContactAddress::of(&user, request.channel);
        let admitted = delivery
            .admit(
                &[delivery.limits.codes_per_ip],
                &request.ip,
                [&address],
                now,
            )
            .await;
        let reservations = match admitted {
            Ok(reservations) => reservations,
            Err(refusal) => {
                delivery
                    .remember_refusal(user.id(), request.channel, &refusal)
                    .await?;
                return Err(refusal);
            }
        };
        let replaced = async {
            let issued = delivery.issue(user.id(), &address)?;
            delivery
                .sign_up_repository
                .replace_code(&issued.code, now)
                .await?;
            Ok(issued)
        }
        .await;
        let (issued, [reservation]) = delivery.release_on_error(reservations, replaced).await?;
        delivery.send(issued, &address, reservation, now).await?;
        Ok(ResendCodeResponse {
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
    use std::num::NonZeroU32;

    use time::Duration;

    use super::*;
    use crate::application::usecases::sign_up::ChannelState;
    use crate::application::usecases::sign_up::register::RegisterSignUpRequest;
    use crate::application::usecases::sign_up::scenario::{
        Scenario, UnansweredWhatsAppGateway, request,
    };
    use crate::enterprise::entities::ResendBlock;
    use crate::enterprise::value_objects::{Email, RateLimit};

    #[tokio::test]
    async fn a_new_code_kills_the_previous_one() {
        let scenario = Scenario::without_interval();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let old = scenario.last_code("phone");
        scenario.resend(user_id, "phone").await.unwrap();

        assert!(matches!(
            scenario.confirm(user_id, "phone", &old).await.err(),
            Some(UseCaseError::CodeInvalid)
        ));
        let new = scenario.last_code("phone");
        assert!(scenario.confirm(user_id, "phone", &new).await.is_ok());
    }

    #[tokio::test]
    async fn resending_waits_60_seconds_and_keeps_the_current_code() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let code = scenario.last_code("email");

        let refused = scenario.resend(user_id, "email").await.err().unwrap();

        assert_eq!(refused.body().error.code, "rate_limited");
        assert!((1..=60).contains(&refused.retry_after_seconds().unwrap()));
        assert!(scenario.confirm(user_id, "email", &code).await.is_ok());
    }

    #[tokio::test]
    async fn the_daily_limit_of_an_address_survives_a_reload() {
        let scenario = Scenario::without_interval();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        for _ in 0..4 {
            scenario.resend(user_id, "email").await.unwrap();
        }

        let refused = scenario.resend(user_id, "email").await.err().unwrap();

        assert_eq!(refused.body().error.code, "daily_limit_reached");
        let email = scenario.verification(user_id).await.email;
        assert_eq!(email.state, ChannelState::CodeSent);
        assert_eq!(email.resend_block, Some(ResendBlock::DailyLimitReached));
        assert!(email.resend_at.is_some());
    }

    #[tokio::test]
    async fn refused_sends_do_not_use_the_address_limits_but_count_for_the_ip() {
        let scenario = Scenario::new();
        scenario.whatsapp.refuse(true);
        let user_id = scenario.register(request()).await.unwrap().user_id;
        for _ in 0..28 {
            assert!(matches!(
                scenario.resend(user_id, "phone").await.err(),
                Some(UseCaseError::ExternalService(_))
            ));
        }
        assert!(matches!(
            scenario.resend(user_id, "phone").await.err(),
            Some(UseCaseError::DailyLimitReached { .. })
        ));
    }

    #[tokio::test]
    async fn the_spending_ceiling_stops_phone_codes_and_alerts_once() {
        let scenario = Scenario::with(|delivery| {
            delivery.budget.daily_ceiling_cents = 200;
            delivery.budget.unit_price_mills = NonZeroU32::new(1_000).unwrap();
            delivery.budget.alert_email = Email::parse("alerta@example.com").ok();
        });
        let mut last = None;
        for index in 0..4 {
            let response = scenario
                .register(RegisterSignUpRequest {
                    email: format!("ana{index}@example.com"),
                    phone: format!("6290000000{index}"),
                    ..request()
                })
                .await
                .unwrap();
            last = Some(response);
        }

        let last = last.unwrap();
        assert_eq!(scenario.whatsapp.sent().len(), 2);
        assert_eq!(last.data.email.state, ChannelState::CodeSent);
        assert_eq!(last.data.phone.state, ChannelState::SendFailed);
        assert_eq!(
            last.data.phone.resend_block,
            Some(ResendBlock::SendingUnavailable)
        );
        let refused = scenario.resend(last.user_id, "phone").await.err().unwrap();
        assert_eq!(refused.body().error.code, "sending_unavailable");
        let alerts: Vec<_> = scenario
            .email
            .sent()
            .into_iter()
            .filter(|message| message.to == "alerta@example.com")
            .collect();
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].text.contains("R$ 2,00"));
    }

    #[tokio::test]
    async fn sends_refused_by_the_provider_do_not_count_for_the_ceiling() {
        let scenario = Scenario::with(|delivery| {
            delivery.budget.daily_ceiling_cents = 100;
            delivery.budget.unit_price_mills = NonZeroU32::new(1_000).unwrap();
        });
        scenario.whatsapp.refuse(true);
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let _ = scenario.resend(user_id, "phone").await;
        scenario.whatsapp.refuse(false);

        assert!(scenario.resend(user_id, "phone").await.is_ok());
    }

    #[tokio::test]
    async fn a_send_with_unknown_outcome_counts_as_sent_and_its_code_works() {
        let whatsapp = Arc::new(UnansweredWhatsAppGateway::default());
        let scenario = Scenario::with(|delivery| {
            delivery.whatsapp_gateway = whatsapp.clone();
            delivery.budget.daily_ceiling_cents = 100;
            delivery.budget.unit_price_mills = NonZeroU32::new(1_000).unwrap();
        });
        let first = scenario.register(request()).await.unwrap();
        assert_eq!(first.data.phone.state, ChannelState::CodeSent);
        assert!(matches!(
            scenario.resend(first.user_id, "phone").await.err(),
            Some(UseCaseError::RateLimited { .. })
        ));

        let second = scenario
            .register(RegisterSignUpRequest {
                email: "bia@example.com".into(),
                phone: "62900000001".into(),
                ..request()
            })
            .await
            .unwrap();
        assert_eq!(
            second.data.phone.resend_block,
            Some(ResendBlock::SendingUnavailable)
        );

        let sent = whatsapp.delivered.sent();
        assert_eq!(sent.len(), 1);
        let confirmed = scenario.confirm(first.user_id, "phone", &sent[0].1).await;
        assert_eq!(confirmed.unwrap().phone.state, ChannelState::Confirmed);
    }

    #[tokio::test]
    async fn a_failure_before_sending_gives_the_address_limits_back() {
        let scenario = Scenario::new();
        let delivery = &scenario.delivery;
        let address = ContactAddress::Email(Email::parse("ana@example.com").unwrap());
        let admit = async || {
            delivery
                .admit(&[], "192.0.2.1", [&address], clock::now())
                .await
        };
        let failed: Result<(), _> = Err(UseCaseError::Internal("db down".into()));

        let error = delivery
            .release_on_error(admit().await.unwrap(), failed)
            .await
            .err();

        assert!(matches!(error, Some(UseCaseError::Internal(_))));
        assert!(admit().await.is_ok());
        assert!(admit().await.is_err());
    }

    #[tokio::test]
    async fn a_confirmed_channel_has_nothing_to_resend() {
        let scenario = Scenario::with(|delivery| {
            delivery.limits.code_interval_per_address =
                RateLimit::rolling("code_interval_per_address", 1, Duration::ZERO);
        });
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let code = scenario.last_code("email");
        scenario.confirm(user_id, "email", &code).await.unwrap();

        assert!(matches!(
            scenario.resend(user_id, "email").await.err(),
            Some(UseCaseError::Conflict(_))
        ));
    }
}
