mod application;
mod context;
mod enterprise;
mod infra;

pub use application::gateways::{
    EMAIL_QUOTA_OVER, EmailGateway, EmailMessage, PushGateway, PushOutcome, PushSubscription,
    SmsGateway, WhatsAppGateway,
};
pub use application::gateways::{
    InMemoryEmailGateway, InMemoryPushGateway, InMemorySmsGateway, InMemoryWhatsAppGateway,
};
pub use application::identity::ConfirmedIdentity;
pub use application::limits::AuthLimits;
pub use application::phone_code_budget::PhoneCodeBudget;
pub use application::ports::{
    AccountDay, AccountSheets, AppointmentHours, DayAgenda, OwnDashboards, OwnRecords,
    PhotoCleaner, Sheet,
};
pub use application::rate_limiter::{RateLimiter, Reservation};
pub use application::usecases::catalogue_broker::{
    CatalogueBroker, ListedBroker, MissingCatalogueItem,
};
pub use application::usecases::push_device::send_due::SendDuePushNoticesUseCase;
pub use context::{AuthConfig, AuthContext, CreciReviewAccounts, MemberSummary};
pub use enterprise::entities::creci_check::CreciCheckAnswer;
pub use enterprise::entities::{
    EndedMembership, MissingBrokerItem, OwnDashboard, OwnField, OwnSection, OwnValue, PublicBroker,
    PublicCreci, TermsSchedule,
};
pub use enterprise::value_objects::{
    Email, LimitWindow, Phone, PublishingItem, RateLimit, Role, WorkspaceKind,
};
pub use infra::crypto::{AccessTokenKeys, AuthKeys};
pub use infra::database::departure::{
    end_membership, may_end_membership, spend_identity, tell_of_departure,
};
pub use infra::database::{ManagerGuard, current_actor};
pub use infra::gateways::{
    EvolutionWhatsAppGateway, MailpitGateway, ResendEmailGateway, WebPushGateway, WhatsAppMode,
};
pub use infra::http::client_ip::resolve_client_ip;
pub use infra::http::{
    ApiDoc, TeamApiDoc, TermsOutdated, for_the_team, platform_router, protect, router,
};
pub use infra::jobs::{
    announce_terms, clean_up, prepare_account_exports, prepare_next_account_export, push_notices,
    send_morning_emails, send_next_morning_email, send_notices, send_push_notices,
};
pub use ipnet::IpNet;

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("auth");
    migrator.dangerous_set_table_name("auth._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
