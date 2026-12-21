mod config;
mod dispatcher;
mod healthcheck;
mod http;

use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use auth::{
    AuthContext, EmailGateway, InMemoryEmailGateway, InMemoryWhatsAppGateway, WhatsAppGateway,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

use crate::config::Config;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("openapi") => {
            println!("{}", http::ApiDoc::openapi().to_pretty_json()?);
            return Ok(());
        }
        Some("healthcheck") => return Ok(healthcheck::run(&config::addr_from_env())?),
        _ => {}
    }

    let config = Config::from_env()?;
    let (email_gateway, whatsapp_gateway) = gateways(config.development)?;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if config.development {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .init();
    }

    let pool = PgPoolOptions::new().connect(&config.database_url).await?;
    migrate(&pool).await?;

    tokio::spawn(dispatcher::run(
        pool.clone(),
        dispatcher::Consumers::new(&pool),
    ));

    let listener = tokio::net::TcpListener::bind(&config.addr).await?;
    tracing::info!(addr = %config.addr, "api listening");
    let auth = AuthContext::new(pool.clone(), config.auth, email_gateway, whatsapp_gateway);
    let router = http::router(pool, auth, config.dev_actor);
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

type Gateways = (Arc<dyn EmailGateway>, Arc<dyn WhatsAppGateway>);

fn gateways(development: bool) -> Result<Gateways, String> {
    if !development {
        return Err(
            "e-mail and WhatsApp gateways are in-memory only and need APP_ENV=development".into(),
        );
    }
    Ok((
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    ))
}

async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    shared_kernel::migrate(pool).await?;
    audit::migrate(pool).await?;
    auth::migrate(pool).await?;
    billing::migrate(pool).await
}

#[cfg(test)]
mod tests;
