use std::sync::Arc;

use shared_kernel::{Actor, SignedInUser, UseCaseError};
use uuid::Uuid;

use super::PendingContactChange;
use super::confirm::{
    ConfirmContactChangeRequest, ConfirmContactChangeResponse, ConfirmContactChangeUseCase,
};
use super::resend_code::{ResendContactCodeRequest, ResendContactCodeUseCase};
use super::start::{StartContactChangeRequest, StartContactChangeUseCase};
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::ports::fakes::FakePasswordHasher;
use crate::application::repositories::traits::UserRepository;
use crate::application::usecases::sign_up::code_delivery::{CodeDelivery, CodeFlow};
use crate::application::usecases::sign_up::scenario::{Scenario, request};
use crate::enterprise::entities::User;
use crate::enterprise::value_objects::ContactChannel;

pub const PASSWORD: &str = "senhalonga1!";
const IP: &str = "192.0.2.1";

pub struct ChangeScenario {
    pub sign_up: Scenario,
    pub delivery: Arc<CodeDelivery>,
    pub signed_in: SignedInUser,
    pub actor: Option<Actor>,
}

impl ChangeScenario {
    pub async fn new() -> Self {
        Self::after(Scenario::without_interval()).await
    }

    pub async fn with_interval() -> Self {
        Self::after(Scenario::new()).await
    }

    async fn after(sign_up: Scenario) -> Self {
        let user_id = sign_up.register(request()).await.unwrap().user_id;
        for channel in ["email", "phone"] {
            let code = sign_up.last_code(channel);
            sign_up.confirm(user_id, channel, &code).await.unwrap();
        }
        Self {
            delivery: Arc::new(CodeDelivery {
                flow: CodeFlow::ContactChange,
                ..sign_up.delivery.as_ref().clone()
            }),
            sign_up,
            signed_in: SignedInUser {
                user_id,
                session_id: Uuid::now_v7(),
            },
            actor: None,
        }
    }

    pub fn last_code(&self, channel: &str) -> String {
        self.sign_up.last_code(channel)
    }

    pub fn messages_sent(&self) -> usize {
        self.sign_up.email.sent().len() + self.sign_up.whatsapp.sent().len()
    }

    pub async fn user(&self) -> User {
        self.sign_up
            .repository
            .find_by_id(self.signed_in.user_id)
            .await
            .unwrap()
            .unwrap()
    }

    pub async fn start(
        &self,
        channel: &str,
        address: &str,
        password: &str,
    ) -> Result<PendingContactChange, UseCaseError> {
        StartContactChangeUseCase {
            contact_change_repository: self.sign_up.repository.clone(),
            current_password: CurrentPasswordCheck::new(
                Arc::new(FakePasswordHasher),
                self.delivery.rate_limiter.clone(),
                self.delivery.limits.clone(),
            ),
            delivery: self.delivery.clone(),
        }
        .handle(
            &self.signed_in,
            StartContactChangeRequest {
                channel: ContactChannel::parse(channel)?,
                address: address.into(),
                current_password: password.into(),
                ip: IP.into(),
            },
        )
        .await
        .map(|response| response.data)
    }

    pub async fn resend(&self, channel: &str) -> Result<PendingContactChange, UseCaseError> {
        ResendContactCodeUseCase {
            contact_change_repository: self.sign_up.repository.clone(),
            delivery: self.delivery.clone(),
        }
        .handle(
            &self.signed_in,
            ResendContactCodeRequest {
                channel: ContactChannel::parse(channel)?,
                ip: IP.into(),
            },
        )
        .await
        .map(|response| response.data)
    }

    pub async fn confirm(
        &self,
        channel: &str,
        code: &str,
    ) -> Result<ConfirmContactChangeResponse, UseCaseError> {
        ConfirmContactChangeUseCase {
            contact_change_repository: self.sign_up.repository.clone(),
            delivery: self.delivery.clone(),
        }
        .handle(
            &self.signed_in,
            self.actor.as_ref(),
            ConfirmContactChangeRequest {
                channel: ContactChannel::parse(channel)?,
                code: code.into(),
            },
        )
        .await
    }
}
