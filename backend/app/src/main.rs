mod account_sheets;
mod appointments;
mod assistant_chat;
mod assistant_config;
mod assistant_members;
mod assistant_records;
mod bodies;
mod catalogue_own_data;
mod catalogue_ports;
mod catalogue_start;
mod channel_routes;
mod charge_mailer;
mod cleanup;
mod config;
mod dashboard_members;
mod dashboard_numbers;
mod deal_properties;
mod deals;
mod departure_route;
mod departures;
mod dispatcher;
mod erase_site;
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
mod morning_agenda;
mod owned_properties;
mod owner_notice_mailer;
mod panics;
mod passwords;
mod personal_books;
mod photo_cleaner;
mod photo_space;
mod property_members;
mod property_owners;
mod rental_fees;
mod reserved_deals;
mod routines;
mod sending;
mod settings;
mod shutdown;
mod site_form;
mod site_lead_mailer;
mod site_limits;
mod site_ports;
mod spend_mailer;
mod storage;
mod terms_routes;
mod uploads;
mod waiting_mailer;

use std::error::Error;
use std::sync::Arc;

use assistant::SpendMailer;
use auth::{AccountSheets, AuthContext, DayAgenda};
use customers::{CustomersContext, LostPropertyFilesUseCase, SiteFormLimits};
use finance::FinanceContext;
use shared_kernel::clock;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

use crate::account_sheets::SheetsOfModules;
use crate::appointments::AppointmentsOfCustomers;
use crate::charge_mailer::EmailChargeMailer;
use crate::cleanup::CleanupStorage;
use crate::config::Config;
use crate::deal_properties::PropertiesOfDeals;
use crate::finance_members::AuthFinanceMembers;
use crate::limits::AuthLimiter;
use crate::lost_property_files::LostFilesOfProperties;
use crate::members::{AuthMemberDirectory, ManagersOfAccount};
use crate::morning_agenda::AgendaOfCustomers;
use crate::owned_properties::PropertiesOfCustomers;
use crate::owner_notice_mailer::EmailOwnerNoticeMailer;
use crate::passwords::AuthPasswords;
use crate::photo_cleaner::PhotosWithoutMetadata;
use crate::photo_space::OperatorAlert;
use crate::property_members::properties_context;
use crate::site_lead_mailer::EmailSiteLeadMailer;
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
    panics::log_only_the_place();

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
    if let Some(command @ (erase_site::ERASE | erase_site::RESERVE)) = command.as_deref() {
        let args: Vec<String> = std::env::args().skip(2).collect();
        let encryption = config.auth.keys.encryption();
        match erase_site::command(command, &args, &encryption, storage.as_ref()).await {
            Ok(text) => println!("{text}"),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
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

    let listener = tokio::net::TcpListener::bind(&config.addr).await?;
    tracing::info!(addr = %config.addr, "api listening");
    settings::log(
        &config.auth,
        config.departures,
        config.referrals_enabled,
        config.owner_notice_retention,
        &config.photo_space,
        chat.is_some(),
        config.push_gateway.is_some(),
        &config.sites,
        &config.catalogue,
        &settings::Server::read(&pool).await,
    );
    let encryption = config.auth.keys.encryption();
    let charge_mailer = Arc::new(EmailChargeMailer {
        pool: pool.clone(),
        email_gateway: config.gateways.email.clone(),
        web_url: config.auth.web_url.clone(),
    });
    let owner_notice_mailer = Arc::new(EmailOwnerNoticeMailer {
        pool: pool.clone(),
        email_gateway: config.gateways.email.clone(),
        web_url: config.auth.web_url.clone(),
        has_properties: config.auth.properties_enabled && config.auth.agency_properties_enabled,
    });
    let web_url = config.auth.web_url.clone();
    let email_gateway = config.gateways.email.clone();
    let alert_email = config.auth.phone_code_budget.alert_email.clone();
    let auth = AuthContext::new(
        pool.clone(),
        config.auth,
        config.gateways.email,
        config.gateways.whatsapp,
        storage.clone(),
    )
    .with_manager_guard(Arc::new(ManagersOfAccount))
    .with_photo_cleaner(Arc::new(PhotosWithoutMetadata::default()))
    .with_push_gateway(config.push_gateway);
    let operator_alert = Arc::new(OperatorAlert {
        to: alert_email,
        email_gateway: email_gateway.clone(),
        rate_limiter: auth.rate_limiter(),
    });
    routines::start_always_in_a_minute("events", &operator_alert, pool.clone(), |pool| {
        let consumers = dispatcher::Consumers::new(&pool);
        dispatcher::run(pool, consumers)
    });
    if let Some(chat) = &chat {
        let mailer = chat.alert_email.as_ref().map(|to| {
            Arc::new(EmailSpendMailer {
                to: to.address().into(),
                email_gateway: email_gateway.clone(),
            }) as Arc<dyn SpendMailer>
        });
        let ceilings = chat.config.ceilings;
        routines::start(
            "spend of the chat",
            &operator_alert,
            (pool.clone(), mailer),
            move |(pool, mailer)| assistant::warn_of_spend(pool, ceilings, mailer),
        );
    }
    let properties = Arc::new(PropertiesOfDeals {
        pool: pool.clone(),
        is_enabled: auth.properties_enabled(),
        is_open_to_agencies: auth.agency_properties_enabled(),
        has_developments: auth.developments_enabled(),
        has_units: auth.development_units_enabled(),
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
        referrals_enabled: config.referrals_enabled,
        visits_enabled: auth.visits_enabled(),
        property_visits_enabled: auth.property_visits_enabled(),
        property_match_enabled: auth.property_match_enabled(),
        proposals_enabled: auth.proposals_enabled(),
        rent_funnel_enabled: auth.rent_funnel_enabled(),
        owner_notice_retention: config.owner_notice_retention,
    };
    routines::start(
        "security notices",
        &operator_alert,
        auth.clone(),
        auth::send_notices,
    );
    routines::start(
        "notices of the terms",
        &operator_alert,
        auth.clone(),
        auth::announce_terms,
    );
    if auth.morning_email_enabled() {
        let agenda: Arc<dyn DayAgenda> = Arc::new(AgendaOfCustomers(pool.clone()));
        routines::start(
            "morning e-mails",
            &operator_alert,
            (auth.clone(), agenda),
            |(auth, agenda)| auth::send_morning_emails(auth, agenda),
        );
    }
    let sheets: Arc<dyn AccountSheets> = Arc::new(SheetsOfModules {
        pool: pool.clone(),
        encryption: customers.encryption.clone(),
    });
    routines::start(
        "files of the whole account",
        &operator_alert,
        (auth.clone(), sheets),
        |(auth, sheets)| auth::prepare_account_exports(auth, sheets),
    );
    routines::start(
        "notices to the devices",
        &operator_alert,
        (auth.clone(), pool.clone()),
        |(auth, pool)| auth::send_push_notices(auth, Arc::new(AppointmentsOfCustomers(pool))),
    );
    routines::start(
        "erasure requests",
        &operator_alert,
        customers.clone(),
        customers::apply_erasures,
    );
    routines::start(
        "e-mails of customers",
        &operator_alert,
        (customers.clone(), owner_notice_mailer),
        |(customers, mailer)| customers::send_owner_notices(customers, mailer),
    );
    routines::start(
        "packages of who left",
        &operator_alert,
        (customers.clone(), waiting_mailer.clone()),
        |(customers, mailer)| customers::deliver_packages(customers, mailer),
    );
    routines::start(
        "departures",
        &operator_alert,
        (customers.clone(), waiting_mailer),
        |(customers, mailer)| customers::follow_departures(customers, mailer),
    );
    let finance = FinanceContext::new(pool.clone(), Arc::new(AuthFinanceMembers(auth.clone())));
    routines::start(
        "statement previews",
        &operator_alert,
        finance.clone(),
        finance::clean_up,
    );
    if auth.auto_charges_enabled() {
        routines::start(
            "charges that enter by themselves",
            &operator_alert,
            finance.clone(),
            finance::enter_charges,
        );
    }
    routines::start(
        "charge notices",
        &operator_alert,
        (finance, charge_mailer),
        |(finance, mailer)| finance::send_charge_notices(finance, mailer),
    );
    routines::start(
        "logins of the chat",
        &operator_alert,
        pool.clone(),
        assistant::clean_up,
    );
    routines::start(
        "dashboards of who left",
        &operator_alert,
        dashboard_members::context(&pool),
        dashboards::clean_up,
    );
    let properties =
        properties_context(pool.clone(), &auth, &customers, config.photo_space.clone());
    let sites = site_ports::context(
        &auth,
        &properties,
        &customers,
        config.sites,
        site_ports::public_pool(&pool),
        &web_url,
    );
    let site_lead_mailer = Arc::new(EmailSiteLeadMailer {
        pool: pool.clone(),
        email_gateway,
        web_url,
        switches: sites.as_ref().map(|sites| sites.switches.clone()),
    });
    routines::start(
        "requests of the sites",
        &operator_alert,
        (pool.clone(), site_lead_mailer),
        |(pool, mailer)| customers::send_site_leads(pool, mailer),
    );
    let storage = CleanupStorage::new(customers.storage.clone(), operator_alert.clone());
    cleanup::start(Arc::new(storage), &auth, &customers, &properties);
    routines::start(
        "watch of the events",
        &operator_alert,
        (pool.clone(), operator_alert.clone()),
        |(pool, alert)| {
            let event_types = dispatcher::Consumers::new(&pool).event_types();
            dispatcher::watch(pool, event_types, alert)
        },
    );
    routines::start(
        "space of the photos",
        &operator_alert,
        (properties.clone(), operator_alert.clone()),
        |(properties, alert)| properties::watch_photo_space(properties, alert),
    );
    let catalogue = catalogue_ports::context(&auth, &properties, config.catalogue);
    let limit = catalogue_start::LIMIT;
    let catalogue = catalogue_start::after_the_first_round(catalogue, limit, &operator_alert).await;
    routines::start(
        "requests of the catalogue",
        &operator_alert,
        catalogue.clone(),
        catalogue::keep_ending_requests,
    );
    routines::start(
        "readings of the catalogue",
        &operator_alert,
        pool.clone(),
        catalogue::clean_up,
    );
    if auth.properties_enabled() {
        routines::start(
            "photos",
            &operator_alert,
            properties,
            properties::prepare_photos,
        );
    }
    let router = http::router(
        pool,
        auth,
        customers,
        http::Configured {
            chat,
            sites,
            catalogue: Some(catalogue),
        },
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
    dashboards::migrate(pool).await?;
    properties::migrate(pool).await?;
    sites::migrate(pool).await?;
    catalogue::migrate(pool).await
}

async fn grant_app_role(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(include_str!("grants.sql"))
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
