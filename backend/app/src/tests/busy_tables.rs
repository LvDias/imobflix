use std::time::{Duration, Instant};

use sqlx::migrate::{MigrateError, Migrator};

use super::*;
use crate::migration::{PATIENCE, Patience, run};

fn migrator(mut migrator: Migrator, schema: &str) -> Migrator {
    migrator.create_schema(schema.to_string());
    migrator.dangerous_set_table_name(format!("{schema}._sqlx_migrations"));
    migrator
}

fn auth_migrator() -> Migrator {
    migrator(sqlx::migrate!("../crates/auth/migrations"), "auth")
}

fn customers_migrator() -> Migrator {
    migrator(
        sqlx::migrate!("../crates/customers/migrations"),
        "customers",
    )
}

fn properties_migrator() -> Migrator {
    migrator(
        sqlx::migrate!("../crates/properties/migrations"),
        "properties",
    )
}

fn finance_migrator() -> Migrator {
    migrator(sqlx::migrate!("../crates/finance/migrations"), "finance")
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
async fn the_partner_of_a_commission_gives_up_on_a_busy_table(pool: PgPool) {
    let version = 20261229190000;
    let tables = "finance.commissions, finance.entries";
    gives_up_on(
        &pool,
        "finance",
        finance_migrator(),
        version,
        tables,
        "commissions.partner_name",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_charges_that_enter_give_up_on_a_busy_table(pool: PgPool) {
    let migrator = finance_migrator();
    let version = 20270101100000;
    let tables = "finance.recurring_charges";
    let created = "recurring_charges.enters_on_due";
    gives_up_on(&pool, "finance", migrator, version, tables, created).await;
}

/// The entries come after the two tables, which were already created when it stops.
#[sqlx::test(migrations = false)]
async fn the_balances_of_the_accounts_give_up_on_a_busy_table(pool: PgPool) {
    let migrator = finance_migrator();
    let version = 20261231210000;
    let created = "account_balances";
    let tables = "finance.entries";
    gives_up_on(&pool, "finance", migrator, version, tables, created).await;
}

/// The table of its entries needs them, and the one of the imports was already created when it stops.
#[sqlx::test(migrations = false)]
async fn the_imports_kept_to_undo_give_up_on_a_busy_table(pool: PgPool) {
    let migrator = finance_migrator();
    let version = 20270101110000;
    let created = "confirmed_imports";
    let tables = "finance.entries";
    gives_up_on(&pool, "finance", migrator, version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_review_of_the_fees_of_the_rentals_gives_up_on_a_busy_table(pool: PgPool) {
    let version = 20261231150000;
    let tables = "finance.entries";
    gives_up_on(
        &pool,
        "finance",
        finance_migrator(),
        version,
        tables,
        "rental_fees",
    )
    .await;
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
async fn the_morning_emails_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20270101140000;
    let tables = "auth.person_events, auth.users";
    let created = "morning_emails";
    gives_up_on(&pool, "auth", auth_migrator(), version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_files_of_the_whole_account_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20270107100000;
    let tables = "auth.notices, auth.users, auth.workspaces";
    let created = "account_exports";
    gives_up_on(&pool, "auth", auth_migrator(), version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_suspended_accounts_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20261229130000;
    let tables = "auth.workspaces";
    let created = "workspaces.suspended_at";
    gives_up_on(&pool, "auth", auth_migrator(), version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_number_that_ends_the_released_addresses_gives_up_on_a_busy_table(pool: PgPool) {
    let version = 20261231170100;
    let tables = "auth.workspaces";
    let created = "workspaces.access_epoch";
    gives_up_on(&pool, "auth", auth_migrator(), version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_notices_of_a_departure_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20261226101700;
    gives_up_on(
        &pool,
        "auth",
        auth_migrator(),
        version,
        "auth.notices",
        "notices.departure_id",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_notice_of_the_site_form_gives_up_on_a_busy_table(pool: PgPool) {
    let migrator = customers_migrator();
    let version = 20261224140000;
    let tables = "customers.lead_form_consents, customers.lead_submissions";
    let created = "lead_form_consents.notice";
    gives_up_on(&pool, "customers", migrator, version, tables, created).await;
}

/// The deals come last: the column of the stages was already added, filled and required when it stops.
#[sqlx::test(migrations = false)]
async fn the_simple_stages_give_up_on_a_busy_table(pool: PgPool) {
    let migrator = customers_migrator();
    let version = 20261228145000;
    let created = "stages.simple_stage";
    let tables = "customers.deals";
    gives_up_on(&pool, "customers", migrator, version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_rental_funnel_gives_up_on_a_busy_table(pool: PgPool) {
    let migrator = customers_migrator();
    let version = 20270106100000;
    let tables = "customers.stages";
    let created = "stages.funnel";
    gives_up_on(&pool, "customers", migrator, version, tables, created).await;
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_a_deal_gives_up_on_a_busy_table(pool: PgPool) {
    let migrator = customers_migrator();
    let version = 20261231140100;
    let tables = "customers.deals";
    gives_up_on(
        &pool,
        "customers",
        migrator,
        version,
        tables,
        "deals.unit_id",
    )
    .await;
}

/// The last of the seven tables it alters: the new ones were already created when it stops.
#[sqlx::test(migrations = false)]
async fn the_packages_of_the_properties_give_up_on_a_busy_table(pool: PgPool) {
    let migrator = properties_migrator();
    let version = 20261228160000;
    let created = "departure_packages";
    let tables = "properties.rental_month_events";
    gives_up_on(&pool, "properties", migrator, version, tables, created).await;
}

/// The history comes after the new table, which was already created when it stops.
#[sqlx::test(migrations = false)]
async fn who_referred_a_property_gives_up_on_a_busy_table(pool: PgPool) {
    let migrator = properties_migrator();
    let version = 20261231230000;
    let tables = "properties.history";
    gives_up_on(&pool, "properties", migrator, version, tables, "referrals").await;
}

#[sqlx::test(migrations = false)]
async fn the_offers_of_the_catalogue_give_up_on_a_busy_table(pool: PgPool) {
    let migrator = properties_migrator();
    let version = 20261231170200;
    let created = "catalogue_offers";
    let tables = "properties.site_listings, properties.site_listing_photos";
    gives_up_on(&pool, "properties", migrator, version, tables, created).await;
}

/// It adds keys to `customers.departures`.
const SETTLEMENTS: i64 = 20261226100700;

/// The customers stop before `SETTLEMENTS`, and a write of somebody else holds the table it needs.
async fn held_before_the_settlements(pool: &PgPool) -> sqlx::Transaction<'static, sqlx::Postgres> {
    create_app_role(pool).await;
    customers_migrator()
        .run_to(SETTLEMENTS - 1, pool)
        .await
        .unwrap();
    let mut busy = pool.begin().await.unwrap();
    sqlx::raw_sql("LOCK TABLE customers.departures IN ROW EXCLUSIVE MODE")
        .execute(&mut *busy)
        .await
        .unwrap();
    busy
}

async fn settlements(pool: &PgPool) -> i64 {
    state(pool, "customers", "departure_settlements").await.1
}

#[sqlx::test(migrations = false)]
async fn the_command_waits_for_a_table_that_is_busy_for_ten_seconds(pool: PgPool) {
    let busy = held_before_the_settlements(&pool).await;
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        busy.rollback().await.unwrap();
    });

    let started = Instant::now();
    run(&pool.connect_options(), &PATIENCE).await.unwrap();

    assert!(started.elapsed() >= Duration::from_secs(10));
    release.await.unwrap();
    assert_eq!(settlements(&pool).await, 1);
    let can_read: bool = sqlx::query_scalar(
        "SELECT has_table_privilege('imobflix_app', 'customers.departure_settlements', 'SELECT')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(can_read);
}

#[sqlx::test(migrations = false)]
async fn the_command_gives_up_on_a_table_that_stays_busy(pool: PgPool) {
    let busy = held_before_the_settlements(&pool).await;
    let patience = Patience {
        wait: Duration::from_millis(100),
        limit: Duration::from_secs(5),
    };

    let started = Instant::now();
    let stopped = run(&pool.connect_options(), &patience).await.unwrap_err();

    assert!(started.elapsed() >= patience.limit - patience.wait);
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(stopped.to_string().contains("lock timeout"), "{stopped}");
    assert_eq!(settlements(&pool).await, 0);
    busy.rollback().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_command_stops_at_once_on_any_other_error(pool: PgPool) {
    held_before_the_settlements(&pool)
        .await
        .rollback()
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE customers.departure_settlements ()")
        .execute(&pool)
        .await
        .unwrap();
    let patience = Patience {
        wait: Duration::from_secs(60),
        ..PATIENCE
    };

    let options = pool.connect_options();
    let stopped = tokio::time::timeout(Duration::from_secs(30), run(&options, &patience))
        .await
        .expect("it waits to try again")
        .unwrap_err();

    assert!(stopped.to_string().contains("already exists"), "{stopped}");
}

#[sqlx::test(migrations = false)]
async fn the_devices_with_reminders_give_up_on_a_busy_table(pool: PgPool) {
    let version = 20270105100000;
    let tables = "auth.sessions";
    gives_up_on(
        &pool,
        "auth",
        auth_migrator(),
        version,
        tables,
        "push_devices",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_logo_on_the_photos_gives_up_on_a_busy_table(pool: PgPool) {
    let migrator = properties_migrator();
    let version = 20270108100000;
    let tables = "properties.photos";
    let created = "photo_logos";
    gives_up_on(&pool, "properties", migrator, version, tables, created).await;
}
