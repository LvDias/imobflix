use std::time::{Duration, Instant};

use sqlx::migrate::{MigrateError, Migrator};

use super::*;

fn migrator(mut migrator: Migrator, schema: &str) -> Migrator {
    migrator.create_schema(schema.to_string());
    migrator.dangerous_set_table_name(format!("{schema}._sqlx_migrations"));
    migrator
}

fn auth_migrator() -> Migrator {
    migrator(sqlx::migrate!("../crates/auth/migrations"), "auth")
}

/// While a write of somebody else holds the tables, the migration stops soon and leaves nothing behind.
/// Once they are free, it applies.
async fn gives_up_on(
    pool: &PgPool,
    schema: &str,
    migrator: Migrator,
    version: i64,
    tables: &str,
    created: &str,
) {
    let mut before = i64::MIN;
    for migration in migrator.iter() {
        if migration.version < version {
            before = before.max(migration.version);
        }
    }
    migrator.run_to(before, pool).await.unwrap();

    let mut busy = pool.begin().await.unwrap();
    let lock = format!("LOCK TABLE {tables} IN ROW EXCLUSIVE MODE");
    sqlx::raw_sql(sqlx::AssertSqlSafe(lock))
        .execute(&mut *busy)
        .await
        .unwrap();
    let started = Instant::now();
    let stopped = tokio::time::timeout(Duration::from_secs(20), migrator.run_to(version, pool))
        .await
        .expect("the migration waits for ever")
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(10));
    let (MigrateError::Execute(error) | MigrateError::ExecuteMigration(error, _)) = stopped else {
        panic!("{stopped}");
    };
    let code = error.as_database_error().and_then(|error| error.code());
    assert_eq!(code.as_deref(), Some("55P03"), "{error}");
    assert_eq!(state(pool, schema, created).await, (before, 0));

    busy.rollback().await.unwrap();
    migrator.run_to(version, pool).await.unwrap();
    assert_eq!(state(pool, schema, created).await, (version, 1));
}

/// The last version applied, and how many of the table or column named exist.
async fn state(pool: &PgPool, schema: &str, created: &str) -> (i64, i64) {
    let query = format!(
        "SELECT (SELECT max(version) FROM {schema}._sqlx_migrations), \
         (SELECT count(DISTINCT table_name) FROM information_schema.columns \
          WHERE table_schema = '{schema}' AND '{created}' IN (table_name, table_name || '.' || column_name))"
    );
    sqlx::query_as(sqlx::AssertSqlSafe(query))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_acceptances_of_the_terms_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20261224130000;
    let tables = "auth.users";
    gives_up_on(
        &pool,
        "auth",
        auth_migrator(),
        version,
        tables,
        "terms_acceptances",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_notices_of_the_terms_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20261224140000;
    let tables = "auth.users";
    gives_up_on(
        &pool,
        "auth",
        auth_migrator(),
        version,
        tables,
        "terms_notices",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_copy_of_the_own_data_gives_up_on_a_busy_table(pool: PgPool) {
    let version = 20261225130000;
    let tables = "auth.person_events, auth.notices, auth.users";
    let created = "previous_emails";
    gives_up_on(&pool, "auth", auth_migrator(), version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_notice_of_the_site_form_gives_up_on_a_busy_table(pool: PgPool) {
    let migrator = migrator(
        sqlx::migrate!("../crates/customers/migrations"),
        "customers",
    );
    let version = 20261224140000;
    let tables = "customers.lead_form_consents, customers.lead_submissions";
    let created = "lead_form_consents.notice";
    gives_up_on(&pool, "customers", migrator, version, tables, created).await;
}
