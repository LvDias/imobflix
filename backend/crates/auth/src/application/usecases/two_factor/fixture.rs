use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;
use uuid::Uuid;

use super::confirm::{ConfirmTwoFactorRequest, ConfirmTwoFactorResponse, ConfirmTwoFactorUseCase};
use super::disable::{DisableTwoFactorRequest, DisableTwoFactorResponse, DisableTwoFactorUseCase};
use super::start::{
    StartTwoFactorRequest, StartTwoFactorResponse, StartTwoFactorUseCase, TwoFactorSetup,
};
use super::verify_second_step::{
    VerifySecondStepRequest, VerifySecondStepResponse, VerifySecondStepUseCase,
};
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::limits::AuthLimits;
use crate::application::ports::Secrets;
use crate::application::ports::fakes::FakePasswordHasher;
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::fakes::{
    InMemoryMembershipRepository, InMemoryNoticeRepository, InMemoryRateLimitRepository,
    InMemorySessionRepository, InMemoryTwoFactorRepository, InMemoryUserRepository,
};
use crate::application::repositories::traits::TwoFactorRepository;
use crate::application::second_step;
use crate::application::session_starter::SessionStarter;
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::{Member, MemberData, TwoFactor, User, UserData};
use crate::enterprise::value_objects::{Email, Phone, Role, WorkspaceKind};
use crate::infra::crypto::AwsLcTotp;
use crate::test_support::secrets;

pub const PASSWORD: &str = "senhalonga1!";
const IP: &str = "192.0.2.1";

pub struct Fixture {
    pub user: User,
    pub secrets: Arc<dyn Secrets>,
    pub two_factors: Arc<InMemoryTwoFactorRepository>,
    pub sessions: Arc<InMemorySessionRepository>,
    pub notices: Arc<InMemoryNoticeRepository>,
    limiter: Arc<RateLimiter>,
    step: i64,
}

impl Fixture {
    pub fn new() -> Self {
        let secrets = secrets();
        Self {
            user: user(Uuid::now_v7(), &format!("fake:{PASSWORD}")),
            two_factors: Arc::default(),
            sessions: Arc::default(),
            notices: Arc::default(),
            limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets.clone(),
            )),
            secrets,
            step: clock::now().unix_timestamp() / 30,
        }
    }

    pub fn code(&self, secret: &str, steps_ahead: i64) -> String {
        AwsLcTotp::code(secret, self.step + steps_ahead)
    }

    pub fn signed_in(&self) -> SignedInUser {
        SignedInUser {
            user_id: self.user.id(),
            session_id: Uuid::now_v7(),
        }
    }

    pub fn user_with(&self, password_hash: &str) -> User {
        user(self.user.id(), password_hash)
    }

    pub fn second_step_token(&self, issued_at: OffsetDateTime) -> String {
        second_step::issue(self.secrets.as_ref(), &self.user, issued_at)
    }

    pub async fn stored(&self) -> Option<TwoFactor> {
        self.two_factors
            .find_by_user_id(self.user.id())
            .await
            .unwrap()
    }

    pub async fn start(&self) -> TwoFactorSetup {
        self.try_start(PASSWORD).await.unwrap().data
    }

    pub async fn enable(&self) -> (String, Vec<String>) {
        let secret = self.start().await.secret;
        let confirmed = self.try_confirm(&self.code(&secret, 0)).await.unwrap();
        (secret, confirmed.data)
    }

    pub async fn try_start(&self, password: &str) -> Result<StartTwoFactorResponse, UseCaseError> {
        StartTwoFactorUseCase::new(
            self.users(),
            self.two_factors.clone(),
            self.current_password(),
            self.codes(),
        )
        .handle(
            &self.signed_in(),
            StartTwoFactorRequest {
                current_password: password.into(),
                ip_subject: IP.into(),
            },
        )
        .await
    }

    pub async fn try_confirm(&self, code: &str) -> Result<ConfirmTwoFactorResponse, UseCaseError> {
        ConfirmTwoFactorUseCase::new(
            self.users(),
            self.two_factors.clone(),
            self.members(),
            self.codes(),
        )
        .handle(
            &self.signed_in(),
            ConfirmTwoFactorRequest { code: code.into() },
        )
        .await
    }

    pub async fn try_disable(
        &self,
        password: &str,
        code: &str,
    ) -> Result<DisableTwoFactorResponse, UseCaseError> {
        DisableTwoFactorUseCase::new(
            self.users(),
            self.two_factors.clone(),
            self.members(),
            self.current_password(),
            self.codes(),
        )
        .handle(
            &self.signed_in(),
            DisableTwoFactorRequest {
                current_password: password.into(),
                code: code.into(),
                ip_subject: IP.into(),
            },
        )
        .await
    }

    pub async fn try_verify(
        &self,
        token: &str,
        code: &str,
    ) -> Result<VerifySecondStepResponse, UseCaseError> {
        VerifySecondStepUseCase::new(
            self.users(),
            self.two_factors.clone(),
            self.members(),
            self.secrets.clone(),
            self.codes(),
            SessionStarter::new(self.sessions.clone(), self.members(), self.secrets.clone()),
        )
        .handle(VerifySecondStepRequest {
            token: token.into(),
            code: code.into(),
            user_agent: String::new(),
        })
        .await
    }

    fn users(&self) -> Arc<InMemoryUserRepository> {
        Arc::new(InMemoryUserRepository {
            users: vec![self.user.clone()],
        })
    }

    fn members(&self) -> Arc<InMemoryMembershipRepository> {
        Arc::new(InMemoryMembershipRepository {
            members: vec![Member::restore(
                Uuid::now_v7(),
                MemberData {
                    workspace_id: Uuid::now_v7(),
                    workspace_kind: WorkspaceKind::Individual,
                    user_id: self.user.id(),
                    role: Role::Owner,
                    finance_granted: false,
                },
            )],
        })
    }

    fn codes(&self) -> TwoFactorCodes {
        TwoFactorCodes::new(
            self.secrets.clone(),
            Arc::new(AwsLcTotp),
            self.limiter.clone(),
            AuthLimits::default(),
            self.notices.clone(),
        )
    }

    fn current_password(&self) -> CurrentPasswordCheck {
        CurrentPasswordCheck::new(
            Arc::new(FakePasswordHasher),
            self.limiter.clone(),
            AuthLimits::default(),
        )
    }
}

fn user(id: Uuid, password_hash: &str) -> User {
    let now = clock::now();
    User::restore(
        id,
        UserData {
            name: "Pessoa Inventada".into(),
            email: Email::parse("ana+crm@example.com").unwrap(),
            phone: Phone::parse("62900000001").unwrap(),
            password_hash: password_hash.into(),
            email_verified_at: Some(now),
            phone_verified_at: Some(now),
        },
    )
}
