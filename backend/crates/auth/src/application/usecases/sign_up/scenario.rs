use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::Verification;
use super::change_phone::{ChangeSignUpPhoneRequest, ChangeSignUpPhoneUseCase};
use super::code_delivery::{CodeDelivery, CodeFlow};
use super::confirm::{ConfirmChannelRequest, ConfirmChannelUseCase};
use super::register::{RegisterSignUpRequest, RegisterSignUpResponse, RegisterSignUpUseCase};
use super::resend_code::{ResendCodeRequest, ResendCodeUseCase};
use super::verification::load_verification;
use crate::application::gateways::{
    InMemoryEmailGateway, InMemoryWhatsAppGateway, WHATSAPP_OUTCOME_UNKNOWN, WhatsAppGateway,
};
use crate::application::limits::AuthLimits;
use crate::application::phone_code_budget::PhoneCodeBudget;
use crate::application::ports::fakes::FakePasswordHasher;
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::fakes::{
    InMemoryRateLimitRepository, InMemorySessionRepository, InMemorySignUpRepository,
};
use crate::application::session_starter::SessionStarter;
use crate::enterprise::entities::TermsSchedule;
use crate::enterprise::value_objects::{ContactChannel, Email, Phone, RateLimit};
use crate::test_support::{code_in, secrets};

pub struct Scenario {
    pub repository: Arc<InMemorySignUpRepository>,
    pub delivery: Arc<CodeDelivery>,
    pub email: Arc<InMemoryEmailGateway>,
    pub whatsapp: Arc<InMemoryWhatsAppGateway>,
    pub sessions: Arc<InMemorySessionRepository>,
}

#[derive(Default)]
pub struct UnansweredWhatsAppGateway {
    pub delivered: InMemoryWhatsAppGateway,
}

#[async_trait]
impl WhatsAppGateway for UnansweredWhatsAppGateway {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError> {
        self.delivered.send_code(phone, code).await?;
        Err(UseCaseError::ExternalService(
            WHATSAPP_OUTCOME_UNKNOWN.into(),
        ))
    }
}

pub fn request() -> RegisterSignUpRequest {
    RegisterSignUpRequest {
        name: "Ana Inventada".into(),
        email: "Ana@Example.com".into(),
        phone: "(62) 90000-0000".into(),
        password: "senhalonga1!".into(),
        terms: true,
        terms_version: "0.1".into(),
        marketing_consent: false,
        marketing_consent_version: "0.1".into(),
        ip: "192.0.2.1".into(),
        invitation: None,
    }
}

pub fn wrong(code: &str) -> String {
    let first = if code.starts_with('0') { '1' } else { '0' };
    format!("{first}{}", &code[1..])
}

impl Scenario {
    pub fn new() -> Self {
        Self::with(|_| {})
    }

    pub fn without_interval() -> Self {
        Self::with(|delivery| {
            delivery.limits.code_interval_per_address =
                RateLimit::rolling("code_interval_per_address", 1, Duration::ZERO);
        })
    }

    pub fn with(adjust: impl FnOnce(&mut CodeDelivery)) -> Self {
        let repository = Arc::new(InMemorySignUpRepository::default());
        let email = Arc::new(InMemoryEmailGateway::default());
        let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
        let mut delivery = CodeDelivery {
            flow: CodeFlow::SignUp,
            sign_up_repository: repository.clone(),
            user_repository: repository.clone(),
            secrets: secrets(),
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            email_gateway: email.clone(),
            whatsapp_gateway: whatsapp.clone(),
            limits: AuthLimits::default(),
            budget: PhoneCodeBudget::default(),
            web_url: "https://imobflix.example".into(),
            support_email: Some(Email::parse("suporte@example.com").unwrap()),
        };
        adjust(&mut delivery);
        Self {
            repository,
            delivery: Arc::new(delivery),
            email,
            whatsapp,
            sessions: Arc::new(InMemorySessionRepository::default()),
        }
    }

    pub fn last_code(&self, channel: &str) -> String {
        match channel {
            "email" => code_in(&self.email.sent().pop().unwrap().text),
            _ => self.whatsapp.sent().pop().unwrap().1,
        }
    }

    pub async fn register(
        &self,
        request: RegisterSignUpRequest,
    ) -> Result<RegisterSignUpResponse, UseCaseError> {
        RegisterSignUpUseCase::new(
            self.delivery.clone(),
            Arc::new(FakePasswordHasher),
            TermsSchedule::default(),
        )
        .handle(request)
        .await
    }

    pub async fn resend(&self, user_id: Uuid, channel: &str) -> Result<Verification, UseCaseError> {
        ResendCodeUseCase::new(self.delivery.clone())
            .handle(ResendCodeRequest {
                user_id,
                channel: ContactChannel::parse(channel)?,
                ip: "192.0.2.1".into(),
            })
            .await
            .map(|response| response.data)
    }

    pub async fn confirm(
        &self,
        user_id: Uuid,
        channel: &str,
        code: &str,
    ) -> Result<Verification, UseCaseError> {
        ConfirmChannelUseCase::new(
            self.delivery.clone(),
            SessionStarter::new(self.sessions.clone(), secrets()),
        )
        .handle(ConfirmChannelRequest {
            user_id,
            channel: ContactChannel::parse(channel)?,
            code: code.into(),
            user_agent: String::new(),
        })
        .await
        .map(|response| response.data)
    }

    pub async fn change_phone(
        &self,
        user_id: Uuid,
        phone: &str,
    ) -> Result<Verification, UseCaseError> {
        ChangeSignUpPhoneUseCase::new(self.delivery.clone())
            .handle(ChangeSignUpPhoneRequest {
                user_id,
                phone: phone.into(),
                ip: "192.0.2.1".into(),
            })
            .await
            .map(|response| response.data)
    }

    pub async fn verification(&self, user_id: Uuid) -> Verification {
        load_verification(
            self.delivery.user_repository.as_ref(),
            self.delivery.sign_up_repository.as_ref(),
            user_id,
            clock::now(),
            self.delivery.max_attempts(),
        )
        .await
        .unwrap()
    }
}
