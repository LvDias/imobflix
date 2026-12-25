mod assistant_chat;
mod assistant_config;
mod assistant_members;
mod assistant_records;
mod bodies;
mod channel_routes;
mod charge_mailer;
mod config;
mod deal_properties;
mod deals;
mod departure_route;
mod departures;
mod dispatcher;
mod finance_members;
mod followed_deals;
mod gateways;
mod healthcheck;
mod http;
mod limits;
mod lost_files;
mod lost_property_files;
mod members;
mod migration;
mod owned_properties;
mod owner_notice_mailer;
mod passwords;
mod personal_books;
mod photo_space;
mod property_members;
mod property_owners;
mod shutdown;
mod spend_mailer;
mod storage;
mod terms_routes;
mod uploads;
mod waiting_mailer;

use std::error::Error;
use std::sync::Arc;

use assistant::SpendMailer;
use auth::AuthContext;
use customers::{CustomersContext, LostPropertyFilesUseCase, SiteFormLimits};
use finance::FinanceContext;
use shared_kernel::clock;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

use crate::charge_mailer::EmailChargeMailer;
use crate::config::Config;
use crate::deal_properties::PropertiesOfDeals;
use crate::finance_members::AuthFinanceMembers;
use crate::limits::AuthLimiter;
use crate::lost_property_files::LostFilesOfProperties;
use crate::members::{AuthMemberDirectory, ManagersOfAccount};
use crate::owned_properties::PropertiesOfCustomers;
use crate::owner_notice_mailer::EmailOwnerNoticeMailer;
use crate::passwords::AuthPasswords;
use crate::photo_space::OperatorAlert;
use crate::property_members::properties_context;
use crate::spend_mailer::EmailSpendMailer;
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
            if let Err(error) = migration::command().await {
                // Never with `?`: Debug also prints the detail, which may show a value of a row.
                eprintln!("{error}");
                std::process::exit(1);
            }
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

    let stopping = shutdown::on_signal()?;
    let chat = assistant_config::chat(|name| std::env::var(name).ok(), stopping.clone())
        .unwrap_or_else(|wrong| {
            tracing::error!(%wrong, "the chat stays off");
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
    let command = std::env::args().nth(1);
    if let Some(command @ ("lost-files" | "lost-property-files")) = command.as_deref() {
        let args: Vec<String> = std::env::args().skip(2).collect();
        let done = if command == "lost-files" {
            let files = customers::lost_files(pool, waiting_mailer, storage);
            lost_files::run(&args, &files, clock::now()).await
        } else {
            let files = LostPropertyFilesUseCase {
                files: Arc::new(LostFilesOfProperties(pool)),
                mailer: waiting_mailer,
                storage,
            };
            lost_files::run_of_property(&args, &files, clock::now()).await
        };
        match done {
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
        has_properties: config.auth.properties_enabled && config.auth.agency_properties_enabled,
    };
    if let Some(chat) = &chat {
        let mailer = chat.alert_email.as_ref().map(|to| {
            Arc::new(EmailSpendMailer {
                to: to.address().into(),
                email_gateway: config.gateways.email.clone(),
            }) as Arc<dyn SpendMailer>
        });
        let ceilings = chat.config.ceilings;
        tokio::spawn(assistant::warn_of_spend(pool.clone(), ceilings, mailer));
    }
    let email_gateway = config.gateways.email.clone();
    let alert_email = config.auth.phone_code_budget.alert_email.clone();
    let auth = AuthContext::new(
        pool.clone(),
        config.auth,
        config.gateways.email,
        config.gateways.whatsapp,
        storage.clone(),
    )
    .with_manager_guard(Arc::new(ManagersOfAccount));
    let properties = Arc::new(PropertiesOfDeals {
        pool: pool.clone(),
        is_enabled: auth.properties_enabled(),
        is_open_to_agencies: auth.agency_properties_enabled(),
        has_developments: auth.developments_enabled(),
    });
    let customers = CustomersContext {
        property_directory: properties.clone(),
        property_lock: properties,
        pool: pool.clone(),
        properties: Arc::new(PropertiesOfCustomers {
            encryption: encryption.clone(),
            photo_space: Some(config.photo_space.clone()),
        }),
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
    let properties =
        properties_context(pool.clone(), &auth, &customers, config.photo_space.clone());
    tokio::spawn(properties::clean_up_photos(properties.clone()));
    tokio::spawn(properties::clean_up_documents(properties.clone()));
    let operator_alert = Arc::new(OperatorAlert {
        to: alert_email,
        email_gateway,
        rate_limiter: auth.rate_limiter(),
    });
    tokio::spawn(dispatcher::watch(
        pool.clone(),
        dispatcher::Consumers::new(&pool).event_types(),
        operator_alert.clone(),
    ));
    tokio::spawn(properties::watch_photo_space(
        properties.clone(),
        operator_alert,
    ));
    if auth.properties_enabled() {
        tokio::spawn(properties::prepare_photos(properties));
    }
    let router = http::router(
        pool,
        auth,
        customers,
        chat,
        config.photo_space,
        config.upload_limits,
        bodies::BodyLimits::default(),
    );
    shutdown::serve(listener, router, stopping, shutdown::LIMIT).await?;
    // Returning would wait, without a limit, for the blocking work of a request that was cut.
    std::process::exit(0)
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
