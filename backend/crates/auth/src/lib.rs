#![allow(
    dead_code,
    unused_imports,
    reason = "base for tasks A1 to A7, still without callers; task I1 deletes this attribute"
)]

mod application;
mod context;
mod enterprise;
mod infra;

pub use application::gateways::{EmailGateway, EmailMessage, SmsGateway, WhatsAppGateway};
pub use application::gateways::{
    InMemoryEmailGateway, InMemorySmsGateway, InMemoryWhatsAppGateway,
};
pub use application::limits::AuthLimits;
pub use application::phone_code_budget::PhoneCodeBudget;
pub use context::{AuthConfig, AuthContext};
pub use enterprise::value_objects::{Email, LimitWindow, Phone, RateLimit};
pub use infra::crypto::{AccessTokenKeys, AuthKeys};
pub use infra::gateways::{
    EvolutionWhatsAppGateway, MailpitGateway, ResendEmailGateway, WhatsAppMode,
};
pub use infra::http::{ApiDoc, protect, router};
pub use ipnet::IpNet;

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("auth");
    migrator.dangerous_set_table_name("auth._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
