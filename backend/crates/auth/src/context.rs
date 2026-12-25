use std::sync::Arc;

use ipnet::IpNet;
use shared_kernel::{Actor, Channel, PageRequest, SignedInUser, Storage, UseCaseError, clock};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

use crate::application::copy_slots::CopySlots;
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::gateways::{EmailGateway, WhatsAppGateway};
use crate::application::limits::AuthLimits;
use crate::application::phone_code_budget::PhoneCodeBudget;
use crate::application::ports::{PasswordHasher, Secrets};
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{
    MemberRepository, SessionRepository, UserRepository,
};
use crate::application::session_starter::SessionStarter;
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::application::usecases::sign_up::code_delivery::{CodeDelivery, CodeFlow};
use crate::application::usecases::terms::TermsCheck;
use crate::enterprise::entities::{ActiveAccount, TermsSchedule};
use crate::enterprise::value_objects::{Email, Role};
use crate::infra::crypto::{
    AccessTokenKeys, Argon2PasswordHasher, AuthKeys, AwsLcSecrets, AwsLcTotp,
};
use crate::infra::database::{
    ManagerGuard, PostgresMemberRepository, PostgresNoticeRepository, PostgresRateLimitRepository,
    PostgresSessionRepository, PostgresSignUpRepository, PostgresTermsRepository,
    PostgresUserRepository,
};

#[derive(Clone)]
pub struct AuthConfig {
    pub keys: AuthKeys,
    pub access_token_keys: AccessTokenKeys,
    pub limits: AuthLimits,
    pub terms: TermsSchedule,
    pub trusted_proxies: Vec<IpNet>,
    pub evolution_webhook_key: Option<String>,
    pub phone_code_budget: PhoneCodeBudget,
    pub web_url: String,
    pub support_email: Option<Email>,
    pub agency_creation_enabled: bool,
    pub sign_up_open: bool,
    pub properties_enabled: bool,
    pub rental_months_enabled: bool,
    pub person_event_retention: Option<Duration>,
}

pub struct MemberSummary {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub is_owner: bool,
}

#[derive(Clone)]
pub struct AuthContext {
    pub(crate) pool: PgPool,
    pub(crate) config: AuthConfig,
    pub(crate) secrets: Arc<dyn Secrets>,
    pub(crate) password_hasher: Arc<dyn PasswordHasher>,
    pub(crate) rate_limiter: Arc<RateLimiter>,
    pub(crate) copy_slots: Arc<CopySlots>,
    pub(crate) email_gateway: Arc<dyn EmailGateway>,
    pub(crate) whatsapp_gateway: Arc<dyn WhatsAppGateway>,
    pub(crate) storage: Arc<dyn Storage>,
    pub(crate) manager_guard: Option<Arc<dyn ManagerGuard>>,
}

impl AuthContext {
    pub fn new(
        pool: PgPool,
        config: AuthConfig,
        email_gateway: Arc<dyn EmailGateway>,
        whatsapp_gateway: Arc<dyn WhatsAppGateway>,
        storage: Arc<dyn Storage>,
    ) -> Self {
        let secrets: Arc<dyn Secrets> = Arc::new(AwsLcSecrets::new(&config.keys));
        Self {
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(PostgresRateLimitRepository::new(pool.clone())),
                secrets.clone(),
            )),
            copy_slots: Arc::default(),
            pool,
            config,
            secrets,
            password_hasher: Arc::new(Argon2PasswordHasher::default()),
            email_gateway,
            whatsapp_gateway,
            storage,
            manager_guard: None,
        }
    }

    pub fn with_manager_guard(mut self, guard: Arc<dyn ManagerGuard>) -> Self {
        self.manager_guard = Some(guard);
        self
    }

    pub fn rate_limiter(&self) -> Arc<RateLimiter> {
        self.rate_limiter.clone()
    }

    pub fn properties_enabled(&self) -> bool {
        self.config.properties_enabled
    }

    /// They are part of the properties, and do not exist without them.
    pub fn rental_months_enabled(&self) -> bool {
        self.config.properties_enabled && self.config.rental_months_enabled
    }

    pub async fn members_with(
        &self,
        workspace_id: Uuid,
        permission: &str,
    ) -> Result<Vec<MemberSummary>, UseCaseError> {
        let everyone = PageRequest {
            page: 1,
            per_page: u32::MAX,
        };
        let (profiles, _) = PostgresMemberRepository::new(self.pool.clone())
            .list(workspace_id, everyone)
            .await?;
        Ok(profiles
            .into_iter()
            .filter(|profile| {
                let actor = profile.member.actor(Channel::Web);
                actor.require(permission).is_ok()
            })
            .map(|profile| MemberSummary {
                id: profile.member.id(),
                user_id: profile.member.user_id(),
                name: profile.name,
                is_owner: profile.member.role() == Role::Owner,
            })
            .collect())
    }

    pub async fn assistant_actor(
        &self,
        user: &SignedInUser,
        workspace_id: Uuid,
    ) -> Result<Actor, UseCaseError> {
        let account = PostgresSessionRepository::new(self.pool.clone())
            .active_account(user, clock::now())
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        if self.terms_check().is_outdated(user.user_id).await? {
            return Err(UseCaseError::TermsOutdated);
        }
        match account {
            ActiveAccount::Chosen(member) if member.workspace_id() == workspace_id => {
                Ok(member.actor(Channel::Assistant))
            }
            ActiveAccount::Chosen(_) => Err(UseCaseError::WorkspaceChanged),
            ActiveAccount::ChoiceRequired => Err(UseCaseError::WorkspaceChoiceRequired),
            ActiveAccount::Missing => Err(UseCaseError::WorkspaceRequired),
        }
    }

    /// For another module to confirm who is signed in before something that cannot be undone.
    pub async fn confirm_password(
        &self,
        user_id: Uuid,
        password: &str,
        ip_subject: &str,
    ) -> Result<(), UseCaseError> {
        let user = PostgresUserRepository::new(self.pool.clone())
            .find_by_id(user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        self.current_password_check()
            .check(&user, password, ip_subject)
            .await
    }

    pub(crate) fn terms_check(&self) -> TermsCheck {
        TermsCheck {
            schedule: self.config.terms.clone(),
            terms_repository: Arc::new(PostgresTermsRepository::new(self.pool.clone())),
        }
    }

    pub(crate) fn current_password_check(&self) -> CurrentPasswordCheck {
        CurrentPasswordCheck::new(
            self.password_hasher.clone(),
            self.rate_limiter.clone(),
            self.config.limits.clone(),
        )
    }

    pub(crate) fn code_delivery(&self, flow: CodeFlow) -> CodeDelivery {
        CodeDelivery {
            flow,
            sign_up_repository: Arc::new(PostgresSignUpRepository::new(self.pool.clone())),
            user_repository: Arc::new(PostgresUserRepository::new(self.pool.clone())),
            secrets: self.secrets.clone(),
            rate_limiter: self.rate_limiter.clone(),
            email_gateway: self.email_gateway.clone(),
            whatsapp_gateway: self.whatsapp_gateway.clone(),
            limits: self.config.limits.clone(),
            budget: self.config.phone_code_budget.clone(),
            web_url: self.config.web_url.clone(),
        }
    }

    pub(crate) fn two_factor_codes(&self) -> TwoFactorCodes {
        TwoFactorCodes::new(
            self.secrets.clone(),
            Arc::new(AwsLcTotp),
            self.rate_limiter.clone(),
            self.config.limits.clone(),
            Arc::new(PostgresNoticeRepository::new(self.pool.clone())),
        )
    }

    pub(crate) fn session_starter(&self) -> SessionStarter {
        SessionStarter::new(
            Arc::new(PostgresSessionRepository::new(self.pool.clone())),
            self.secrets.clone(),
        )
    }
}
