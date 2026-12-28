use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ipnet::IpNet;
use shared_kernel::{Actor, Channel, PageRequest, SignedInUser, Storage, UseCaseError, clock};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::copy_slots::CopySlots;
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::gateways::{EmailGateway, PushGateway, WhatsAppGateway};
use crate::application::identity::{ConfirmedIdentity, IdentityCheck};
use crate::application::limits::AuthLimits;
use crate::application::phone_code_budget::PhoneCodeBudget;
use crate::application::ports::{
    AccountSheets, OwnDashboards, OwnRecords, PasswordHasher, PhotoCleaner, PlatformAccess, Secrets,
};
use crate::application::rate_limiter::{RateLimiter, Reservation};
use crate::application::repositories::traits::{
    MemberRepository, SessionRepository, UserRepository,
};
use crate::application::session_starter::SessionStarter;
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::application::usecases::catalogue_broker::{
    self, CRECI_SEARCHED, CRECI_SEARCHES, CatalogueBroker, ListedBroker, MissingCatalogueItem,
};
use crate::application::usecases::push_device::choose::ChoosePushDeviceUseCase;
use crate::application::usecases::sign_up::code_delivery::{CodeDelivery, CodeFlow};
use crate::application::usecases::terms::TermsCheck;
use crate::enterprise::entities::creci_check::{CreciCheckAnswer, comparable_number};
use crate::enterprise::entities::{ActiveAccount, PublicBroker, TermsSchedule};
use crate::enterprise::value_objects::{Email, Role};
use crate::infra::crypto::{
    AccessTokenKeys, Argon2PasswordHasher, AuthKeys, AwsLcSecrets, AwsLcTotp,
};
use crate::infra::database::postgres_creci_check_repository;
use crate::infra::database::postgres_platform_access::PostgresPlatformAccess;
use crate::infra::database::{
    ManagerGuard, PostgresCatalogueBrokerRepository, PostgresMemberRepository,
    PostgresNoticeRepository, PostgresPublicBrokerRepository, PostgresPushDeviceRepository,
    PostgresRateLimitRepository, PostgresSessionRepository, PostgresSignUpRepository,
    PostgresTermsRepository, PostgresTwoFactorRepository, PostgresUserRepository,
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
    pub departures_enabled: bool,
    pub sign_up_open: bool,
    pub own_account_inviters: Vec<Uuid>,
    pub properties_enabled: bool,
    pub developments_enabled: bool,
    pub development_units_enabled: bool,
    pub rental_months_enabled: bool,
    pub ad_texts_enabled: bool,
    pub rental_fees_enabled: bool,
    pub transfer_shares_enabled: bool,
    pub agency_properties_enabled: bool,
    pub contract_templates_enabled: bool,
    pub contract_extra_fields_enabled: bool,
    pub visits_enabled: bool,
    pub property_visits_enabled: bool,
    pub owner_search_enabled: bool,
    pub account_balances_enabled: bool,
    pub undo_import_enabled: bool,
    pub auto_charges_enabled: bool,
    pub property_match_enabled: bool,
    pub proposals_enabled: bool,
    pub rent_funnel_enabled: bool,
    pub proposals_on_home_enabled: bool,
    pub authorization_fee_hint_enabled: bool,
    pub morning_email_enabled: bool,
    pub account_export_enabled: bool,
    pub person_event_retention: Option<Duration>,
    /// None: turned off, without the block of the profile nor the area of the team.
    pub creci_review: Option<CreciReviewAccounts>,
}

/// For whom the block of the profile appears: a person with any account of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreciReviewAccounts {
    All,
    Only(BTreeSet<Uuid>),
}

impl AuthConfig {
    /// The accounts that may invite somebody to create an account of their own. None: every individual one.
    pub fn only_own_account_inviters(&self) -> Option<Vec<Uuid>> {
        (!self.sign_up_open && !self.own_account_inviters.is_empty())
            .then(|| self.own_account_inviters.clone())
    }
}

pub struct MemberSummary {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub is_owner: bool,
    pub is_person_removed: bool,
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
    pub(crate) own_dashboards: Option<Arc<dyn OwnDashboards>>,
    pub(crate) own_records: Option<Arc<dyn OwnRecords>>,
    pub(crate) account_sheets: Option<Arc<dyn AccountSheets>>,
    /// None: every individual one.
    pub(crate) site_accounts: Option<Arc<[Uuid]>>,
    pub(crate) catalogue_accounts: Arc<[Uuid]>,
    pub(crate) platform_access: Arc<dyn PlatformAccess>,
    pub(crate) photo_cleaner: Option<Arc<dyn PhotoCleaner>>,
    /// None: the reminders with the site closed are off.
    pub(crate) push_gateway: Option<Arc<dyn PushGateway>>,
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
            platform_access: Arc::new(PostgresPlatformAccess::new(pool.clone())),
            photo_cleaner: None,
            push_gateway: None,
            pool,
            config,
            secrets,
            password_hasher: Arc::new(Argon2PasswordHasher::default()),
            email_gateway,
            whatsapp_gateway,
            storage,
            manager_guard: None,
            own_dashboards: None,
            own_records: None,
            account_sheets: None,
            site_accounts: Some(Arc::default()),
            catalogue_accounts: Arc::default(),
        }
    }

    pub fn with_manager_guard(mut self, guard: Arc<dyn ManagerGuard>) -> Self {
        self.manager_guard = Some(guard);
        self
    }

    pub fn with_own_records(mut self, records: Arc<dyn OwnRecords>) -> Self {
        self.own_records = Some(records);
        self
    }

    /// Without them, the routes of the file of the account do not exist.
    pub fn with_account_sheets(mut self, sheets: Arc<dyn AccountSheets>) -> Self {
        self.account_sheets = Some(sheets);
        self
    }

    pub fn with_own_dashboards(mut self, dashboards: Arc<dyn OwnDashboards>) -> Self {
        self.own_dashboards = Some(dashboards);
        self
    }

    /// The accounts that may have a site: `None` for every individual one, and an empty list while the sites are off.
    pub fn with_site_accounts(mut self, accounts: Option<Vec<Uuid>>) -> Self {
        self.site_accounts = accounts.map(Into::into);
        self
    }

    /// Without one, no photo of the area of the team is answered.
    pub fn with_photo_cleaner(mut self, cleaner: Arc<dyn PhotoCleaner>) -> Self {
        self.photo_cleaner = Some(cleaner);
        self
    }

    pub fn with_push_gateway(mut self, gateway: Option<Arc<dyn PushGateway>>) -> Self {
        self.push_gateway = gateway;
        self
    }

    /// The accounts of the list of the catalogue between brokers. None while it is turned off.
    pub fn with_catalogue_accounts(mut self, accounts: Vec<Uuid>) -> Self {
        self.catalogue_accounts = accounts.into();
        self
    }

    /// The same context, with the files read and erased by another storage.
    pub fn with_storage(mut self, storage: Arc<dyn Storage>) -> Self {
        self.storage = storage;
        self
    }

    pub fn rate_limiter(&self) -> Arc<RateLimiter> {
        self.rate_limiter.clone()
    }

    pub fn properties_enabled(&self) -> bool {
        self.config.properties_enabled
    }

    /// They are part of the properties, and do not exist without them.
    pub fn agency_properties_enabled(&self) -> bool {
        self.config.properties_enabled && self.config.agency_properties_enabled
    }

    pub fn visits_enabled(&self) -> bool {
        self.config.visits_enabled
    }

    /// They are part of the visits and of the properties, and do not exist without both.
    pub fn property_visits_enabled(&self) -> bool {
        self.config.properties_enabled
            && self.config.visits_enabled
            && self.config.property_visits_enabled
    }

    /// It is part of the search of the properties, and does not exist without them.
    pub fn owner_search_enabled(&self) -> bool {
        self.config.properties_enabled && self.config.owner_search_enabled
    }

    pub fn account_balances_enabled(&self) -> bool {
        self.config.account_balances_enabled
    }

    pub fn undo_import_enabled(&self) -> bool {
        self.config.undo_import_enabled
    }

    pub fn auto_charges_enabled(&self) -> bool {
        self.config.auto_charges_enabled
    }

    pub fn property_match_enabled(&self) -> bool {
        self.config.property_match_enabled
    }

    pub fn proposals_enabled(&self) -> bool {
        self.config.proposals_enabled
    }

    pub fn rent_funnel_enabled(&self) -> bool {
        self.config.rent_funnel_enabled
    }

    pub fn proposals_on_home_enabled(&self) -> bool {
        self.config.proposals_enabled && self.config.proposals_on_home_enabled
    }

    pub fn morning_email_enabled(&self) -> bool {
        self.config.morning_email_enabled
    }

    pub fn departures_enabled(&self) -> bool {
        self.config.departures_enabled
    }

    /// They are part of the properties, and do not exist without them.
    pub fn developments_enabled(&self) -> bool {
        self.config.properties_enabled && self.config.developments_enabled
    }

    /// Part of the developments, and only with them.
    pub fn development_units_enabled(&self) -> bool {
        self.developments_enabled() && self.config.development_units_enabled
    }

    /// They are part of the properties, and do not exist without them.
    pub fn rental_months_enabled(&self) -> bool {
        self.config.properties_enabled && self.config.rental_months_enabled
    }

    /// They are part of the properties, and do not exist without them.
    pub fn ad_texts_enabled(&self) -> bool {
        self.config.properties_enabled && self.config.ad_texts_enabled
    }

    /// They come from the months of the rentals, and do not exist without them.
    pub fn rental_fees_enabled(&self) -> bool {
        self.rental_months_enabled() && self.config.rental_fees_enabled
    }

    /// The percentages divide the transfers of the months, and do not exist without them.
    pub fn transfer_shares_enabled(&self) -> bool {
        self.rental_months_enabled() && self.config.transfer_shares_enabled
    }

    pub fn contract_templates_enabled(&self) -> bool {
        self.config.contract_templates_enabled
    }

    /// They are fields of the templates, and do not exist without them.
    pub fn contract_extra_fields_enabled(&self) -> bool {
        self.contract_templates_enabled() && self.config.contract_extra_fields_enabled
    }

    pub fn creci_review_enabled(&self) -> bool {
        self.config.creci_review.is_some()
    }

    /// Whether the block of the profile exists for this person. The profile is of the person, so the account that is
    /// open now says nothing.
    pub async fn creci_review_reaches(&self, user_id: Uuid) -> Result<bool, UseCaseError> {
        match &self.config.creci_review {
            None => Ok(false),
            Some(CreciReviewAccounts::All) => Ok(true),
            Some(CreciReviewAccounts::Only(accounts)) => {
                postgres_creci_check_repository::takes_part(&self.pool, user_id, accounts).await
            }
        }
    }

    /// The only question that the others ask about the check of somebody. Read at each request and never kept;
    /// it answers also with the review off, because who is barred stays so. An error is a refusal.
    /// It compares exactly, with nothing cleaned: a migration that rewrites the name, the professional name, the document
    /// or the number, state or type of the CRECI in `auth.broker_profiles` bars every approved broker at once, unless it
    /// rewrites the copy in `auth.creci_checks` too.
    pub async fn creci_check(&self, user_id: Uuid) -> Result<CreciCheckAnswer, UseCaseError> {
        postgres_creci_check_repository::answer(&self.pool, user_id).await
    }

    /// The same account, read through another set of connections.
    pub fn reading_through(self, pool: PgPool) -> Self {
        Self { pool, ..self }
    }

    /// The owner of an individual account that is neither suspended nor closed.
    pub async fn public_broker(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<PublicBroker>, UseCaseError> {
        PostgresPublicBrokerRepository::new(self.pool.clone())
            .find(workspace_id)
            .await
    }

    /// The photo of the same person as it was sent, with its metadata: never to be shown like that.
    pub async fn broker_photo(&self, workspace_id: Uuid) -> Result<Option<Vec<u8>>, UseCaseError> {
        let photo = PostgresPublicBrokerRepository::new(self.pool.clone())
            .photo(workspace_id)
            .await?;
        match photo {
            Some(photo) => self.storage.read(photo.workspace_id, &photo.key).await,
            None => Ok(None),
        }
    }

    fn catalogue_repository(&self) -> PostgresCatalogueBrokerRepository {
        PostgresCatalogueBrokerRepository::new(self.pool.clone())
    }

    /// Who of the list takes part in the catalogue at this moment. Never to be kept.
    pub async fn catalogue_brokers(
        &self,
        listed: &[ListedBroker],
    ) -> Result<Vec<CatalogueBroker>, UseCaseError> {
        let ids: Vec<Uuid> = listed.iter().map(|account| account.workspace_id).collect();
        let found = self.catalogue_repository().find(&ids).await?;
        Ok(catalogue_broker::taking_part(listed, &found))
    }

    /// `None` for an account that no change of the profile brings in: an agency, suspended, closed or without its owner.
    pub async fn missing_for_the_catalogue(
        &self,
        listed: &ListedBroker,
    ) -> Result<Option<Vec<MissingCatalogueItem>>, UseCaseError> {
        let ids = [listed.workspace_id];
        let found = self.catalogue_repository().find(&ids).await?;
        let broker = found.first();
        Ok(broker.map(|(_, broker)| catalogue_broker::missing(listed, broker)))
    }

    /// The number of each account that ends the addresses released before it went up.
    pub async fn access_epochs(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, i64>, UseCaseError> {
        self.catalogue_repository()
            .access_epochs(workspace_ids)
            .await
    }

    /// The member of this person in the account. `None` for who left it. Only for the own account of who reads.
    pub async fn member_of(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        self.catalogue_repository()
            .member_of(workspace_id, user_id)
            .await
    }

    /// By member, everybody who was ever in the account, also who left. Empty when it only ever had one person.
    /// Only for the own account of who reads: another one never learns who is in it.
    pub async fn member_names(
        &self,
        workspace_id: Uuid,
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError> {
        self.catalogue_repository().member_names(workspace_id).await
    }

    /// All of them or none, each with its state and number. One that this account searched today does not count again.
    pub async fn count_creci_searches(
        &self,
        workspace_id: Uuid,
        crecis: &[(&str, &str)],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let marked = crecis.iter().map(|(state, number)| {
            let (state, number) = (state.trim().to_uppercase(), comparable_number(number));
            format!("{workspace_id}/{state}/{number}")
        });
        let marked: Vec<String> = marked.collect();
        let subject = workspace_id.to_string();
        self.rate_limiter
            .count_new((CRECI_SEARCHES, &subject), (CRECI_SEARCHED, &marked), now)
            .await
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
                is_person_removed: profile.is_person_removed,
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
            ActiveAccount::Suspended(member) if member.workspace_id() == workspace_id => {
                Err(UseCaseError::AccountSuspended)
            }
            ActiveAccount::Chosen(_) | ActiveAccount::Suspended(_) => {
                Err(UseCaseError::WorkspaceChanged)
            }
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

    /// The password and, for who uses it, the second step. Nothing is spent until `spend_identity`.
    pub async fn confirm_identity(
        &self,
        signed_in: &SignedInUser,
        password: &str,
        code: Option<&str>,
        ip_subject: &str,
        now: OffsetDateTime,
    ) -> Result<ConfirmedIdentity, UseCaseError> {
        self.identity_check()
            .confirm(signed_in, password, code, ip_subject, now)
            .await
    }

    /// After what the identity was confirmed for ended, well or not.
    pub async fn finish_identity<T>(
        &self,
        identity: ConfirmedIdentity,
        ended: Result<T, UseCaseError>,
        now: OffsetDateTime,
    ) -> Result<T, UseCaseError> {
        self.identity_check().finish(identity, ended, now).await
    }

    /// Every attempt counts, also a right one.
    pub async fn count_departure(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let limit = self.config.limits.departures_per_user;
        let _ = self
            .rate_limiter
            .reserve(&[(limit, &user_id.to_string())], now)
            .await?;
        Ok(())
    }

    /// To be released when nobody was removed.
    pub async fn reserve_removal(
        &self,
        admin_member_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Reservation, UseCaseError> {
        let limit = self.config.limits.removals_per_admin;
        self.rate_limiter
            .reserve(&[(limit, &admin_member_id.to_string())], now)
            .await
    }

    pub(crate) fn choose_push_device(&self) -> Option<ChoosePushDeviceUseCase> {
        Some(ChoosePushDeviceUseCase {
            devices: Arc::new(PostgresPushDeviceRepository::new(self.pool.clone())),
            gateway: self.push_gateway.clone()?,
            secrets: self.secrets.clone(),
        })
    }

    pub(crate) fn identity_check(&self) -> IdentityCheck {
        IdentityCheck {
            user_repository: Arc::new(PostgresUserRepository::new(self.pool.clone())),
            two_factor_repository: Arc::new(PostgresTwoFactorRepository::new(self.pool.clone())),
            current_password: self.current_password_check(),
            codes: self.two_factor_codes(),
        }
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
            support_email: self.config.support_email.clone(),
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
