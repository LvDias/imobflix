use std::error::Error;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgConnectOptions;
use tokio::time::Instant;

use crate::{grant_app_role, migrate};

const LOCK_TIMEOUT: &str = "55P03";

pub struct Patience {
    /// Between two attempts, so that whoever waits behind the migration goes on.
    pub wait: Duration,
    /// No attempt starts after this long.
    pub limit: Duration,
}

pub const PATIENCE: Patience = Patience {
    wait: Duration::from_secs(5),
    limit: Duration::from_secs(120),
};

pub async fn command() -> Result<(), Box<dyn Error>> {
    let url = std::env::var("MIGRATION_DATABASE_URL")
        .map_err(|_| "MIGRATION_DATABASE_URL is required")?;
    run(&url.parse()?, &PATIENCE).await
}

/// Applies what is pending. Only a busy table is tried again: any other error stops at once.
pub async fn run(options: &PgConnectOptions, patience: &Patience) -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    let mut attempt = 1;
    loop {
        let Err(error) = apply(options).await else {
            return Ok(());
        };
        if !is_busy_table(&*error) || started.elapsed() + patience.wait > patience.limit {
            return Err(error);
        }
        let seconds = patience.wait.as_secs();
        println!("attempt {attempt}: a table is busy, trying again in {seconds} s: {error}");
        tokio::time::sleep(patience.wait).await;
        attempt += 1;
    }
}

/// With its own connection: a migration that fails keeps the lock of the migrator until it closes.
async fn apply(options: &PgConnectOptions) -> Result<(), Box<dyn Error>> {
    let pool = PgPool::connect_with(options.clone()).await?;
    let applied = async {
        migrate(&pool).await?;
        grant_app_role(&pool).await?;
        Ok(())
    }
    .await;
    pool.close().await;
    applied
}

fn is_busy_table(error: &(dyn Error + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        if let Some(sqlx::Error::Database(error)) = error.downcast_ref() {
            return error.code().as_deref() == Some(LOCK_TIMEOUT);
        }
        cause = error.source();
    }
    false
}
