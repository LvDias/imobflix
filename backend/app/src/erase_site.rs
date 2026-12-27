use shared_kernel::{Encryption, Storage, UseCaseError};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

pub const ERASE: &str = "erase-site";
pub const RESERVE: &str = "reserve-site-addresses";
const USAGE: &str = "usage: erase-site <account>";

/// As the owner of the tables: the role of the API erases nothing of a site.
pub async fn command(
    name: &str,
    args: &[String],
    encryption: &Encryption,
    storage: &dyn Storage,
) -> Result<String, String> {
    let url = std::env::var("MIGRATION_DATABASE_URL")
        .map_err(|_| "nothing changed: MIGRATION_DATABASE_URL is required")?;
    // Never the cause: it may show the address with the password.
    let owner = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .map_err(|_| "nothing changed: the database of MIGRATION_DATABASE_URL did not answer")?;
    if name == RESERVE {
        let addresses = std::io::read_to_string(std::io::stdin())
            .map_err(|_| "nothing changed: the addresses could not be read")?;
        return reserve(&addresses, &owner, encryption).await;
    }
    run(args, &owner, encryption, storage).await
}

/// After a restore of the backup, with the addresses of before it, one in each line: the ones that no site has now were of
/// accounts that were lost, and an old link would open the site of whoever chose them.
pub async fn reserve(
    addresses: &str,
    owner: &PgPool,
    encryption: &Encryption,
) -> Result<String, String> {
    let addresses: Vec<String> = addresses.split_whitespace().map(str::to_string).collect();
    if addresses.is_empty() {
        return Err(format!("nothing changed: {RESERVE} got no address"));
    }
    let reserved = async {
        let mut tx = owner.begin().await?;
        let reserved = sites::retire_addresses(&mut tx, encryption, &addresses).await?;
        tx.commit().await?;
        Ok(reserved)
    };
    let reserved = reserved
        .await
        .map_err(|error: UseCaseError| format!("nothing changed: {error}"))?;
    Ok(format!(
        "RESERVED: {reserved} addresses that nobody can choose again"
    ))
}

/// Only of an account that is closed and whose wait is over, as `erase-account.sql`, which refuses to go on before this.
/// It may be run again: what was already erased is not a mistake.
pub async fn run(
    args: &[String],
    owner: &PgPool,
    encryption: &Encryption,
    storage: &dyn Storage,
) -> Result<String, String> {
    let [account] = args else {
        return Err(USAGE.into());
    };
    let account: Uuid = account
        .parse()
        .map_err(|_| format!("{account} is not an id\n{USAGE}"))?;
    let retired = erase(owner, encryption, account)
        .await
        .map_err(|error| format!("nothing changed: {error}"))?;
    sites::erase_portraits(storage, account)
        .await
        .map_err(|error| {
            format!("the site was erased, but not all of its photos: run it again: {error}")
        })?;
    Ok(format!(
        "the site is erased: {retired} addresses that nobody can choose again"
    ))
}

async fn erase(owner: &PgPool, encryption: &Encryption, account: Uuid) -> Result<i64, String> {
    let said = |error: sqlx::Error| error.to_string();
    let mut tx = owner.begin().await.map_err(said)?;
    sqlx::query("SET LOCAL lock_timeout = '10s'")
        .execute(&mut *tx)
        .await
        .map_err(said)?;
    // The lock makes a `reopen` wait, or be seen here.
    let may_erase: Option<bool> = sqlx::query_scalar(
        "SELECT c.erase_from <= now() AND u.deleted_at IS NOT NULL AND w.suspended_at IS NULL \
         FROM auth.account_closures c JOIN auth.users u ON u.id = c.user_id \
         JOIN auth.workspaces w ON w.id = c.workspace_id \
         WHERE c.workspace_id = $1 AND c.withdrawn_at IS NULL FOR UPDATE OF c, w",
    )
    .bind(account)
    .fetch_optional(&mut *tx)
    .await
    .map_err(said)?;
    match may_erase {
        None => return Err("no closed account has this id".into()),
        Some(false) => {
            return Err("the account still waits, is suspended or has its login open".into());
        }
        Some(true) => {}
    }
    let addresses: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sites.addresses WHERE workspace_id = $1")
            .bind(account)
            .fetch_one(&mut *tx)
            .await
            .map_err(said)?;
    sites::erase_site(&mut tx, encryption, account)
        .await
        .map_err(|error: UseCaseError| error.to_string())?;
    tx.commit().await.map_err(said)?;
    Ok(addresses)
}
