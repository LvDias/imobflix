#[cfg(test)]
mod assistant_chat;
mod assistant_config;
mod assistant_members;
mod assistant_records;
mod channel_routes;
mod charge_mailer;
mod config;
mod deals;
mod departure_route;
// The route that calls it comes with the page of the departure.
#[cfg(test)]
mod departures;
mod dispatcher;
mod finance_members;
mod gateways;
mod healthcheck;
mod http;
mod limits;
mod lost_files;
mod members;
mod owner_notice_mailer;
mod passwords;
mod personal_books;
mod property_members;
mod storage;
mod terms_routes;
mod uploads;
mod waiting_mailer;

use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use auth::AuthContext;
use customers::{CustomersContext, SiteFormLimits};
use finance::FinanceContext;
use shared_kernel::clock;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

use crate::charge_mailer::EmailChargeMailer;
use crate::config::Config;
use crate::finance_members::AuthFinanceMembers;
use crate::limits::AuthLimiter;
use crate::members::{AuthMemberDirectory, ManagersOfAccount};
use crate::owner_notice_mailer::EmailOwnerNoticeMailer;
use crate::passwords::AuthPasswords;
use crate::storage::PublicUrlStorage;
use crate::waiting_mailer::EmailWaitingMailer;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("openapi") => {
            println!("{}", http::ApiDoc::openapi().to_pretty_json()?);
            return Ok(());
        }
        Some("migrate") => {
            let url = std::env::var("MIGRATION_DATABASE_URL")
                .map_err(|_| "MIGRATION_DATABASE_URL is required")?;
            let pool = PgPool::connect(&url).await?;
            migrate(&pool).await?;
            grant_app_role(&pool).await?;
            println!("migrations applied");
            return Ok(());
        }
        Some("healthcheck") => return Ok(healthcheck::run(&config::addr_from_env())?),
        _ => {}
    }

    let config = Config::from_env()?;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if config.development {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .init();
    }

    let assistant = assistant_config::assistant_config(|name| std::env::var(name).ok())
        .unwrap_or_else(|wrong| {
            tracing::error!(wrong, "the chat stays off");
            None
        });
    let pool = PgPoolOptions::new().connect(&config.database_url).await?;

    let storage = Arc::new(PublicUrlStorage::new(config.storage));
    let alert_email = &config.auth.phone_code_budget.alert_email;
    let waiting_mailer = Arc::new(EmailWaitingMailer {
        pool: pool.clone(),
        email_gateway: config.gateways.email.clone(),
        web_url: config.auth.web_url.clone(),
        alert_email: alert_email.as_ref().map(|email| email.address().to_owned()),
    });
    // Before anything runs or listens: it goes in the container of the API, next to it.
    if let Some("lost-files") = std::env::args().nth(1).as_deref() {
        let files = customers::lost_files(pool, waiting_mailer, storage);
        let args: Vec<String> = std::env::args().skip(2).collect();
        match lost_files::run(&args, &files, clock::now()).await {
            Ok(text) => println!("{text}"),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    tokio::spawn(dispatcher::run(
        pool.clone(),
        dispatcher::Consumers::new(&pool),
    ));

    let listener = tokio::net::TcpListener::bind(&config.addr).await?;
    tracing::info!(addr = %config.addr, "api listening");
    let encryption = config.auth.keys.encryption();
    let charge_mailer = EmailChargeMailer {
        pool: pool.clone(),
        email_gateway: config.gateways.email.clone(),
        web_url: config.auth.web_url.clone(),
    };
    let owner_notice_mailer = EmailOwnerNoticeMailer {
        pool: pool.clone(),
        email_gateway: config.gateways.email.clone(),
        web_url: config.auth.web_url.clone(),
    };
    let auth = AuthContext::new(
        pool.clone(),
        config.auth,
        config.gateways.email,
        config.gateways.whatsapp,
        storage.clone(),
    )
    .with_manager_guard(Arc::new(ManagersOfAccount));
    let customers = CustomersContext {
        pool: pool.clone(),
        encryption,
        members: Arc::new(AuthMemberDirectory::new(pool.clone())),
        managers: Arc::new(ManagersOfAccount),
        limits: Arc::new(AuthLimiter(auth.rate_limiter())),
        passwords: Arc::new(AuthPasswords(auth.clone())),
        deal_stopped_after_days: 7,
        storage,
        site_form_limits: SiteFormLimits::default(),
        departures: config.departures,
    };
    tokio::spawn(auth::send_notices(auth.clone()));
    tokio::spawn(auth::announce_terms(auth.clone()));
    tokio::spawn(auth::clean_up(auth.clone()));
    tokio::spawn(customers::clean_up(customers.clone()));
    tokio::spawn(customers::apply_erasures(customers.clone()));
    tokio::spawn(customers::send_owner_notices(
        customers.clone(),
        Arc::new(owner_notice_mailer),
    ));
    tokio::spawn(customers::deliver_packages(
        customers.clone(),
        waiting_mailer.clone(),
    ));
    tokio::spawn(customers::follow_departures(
        customers.clone(),
        waiting_mailer,
    ));
    let finance = FinanceContext::new(pool.clone(), Arc::new(AuthFinanceMembers(auth.clone())));
    tokio::spawn(finance::clean_up(finance.clone()));
    tokio::spawn(finance::send_charge_notices(
        finance,
        Arc::new(charge_mailer),
    ));
    tokio::spawn(assistant::clean_up(pool.clone()));
    let router = http::router(pool, auth, customers, assistant, config.upload_limits);
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    shared_kernel::migrate(pool).await?;
    audit::migrate(pool).await?;
    auth::migrate(pool).await?;
    billing::migrate(pool).await?;
    customers::migrate(pool).await?;
    finance::migrate(pool).await?;
    assistant::migrate(pool).await?;
    properties::migrate(pool).await
}

async fn grant_app_role(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(include_str!("grants.sql"))
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
