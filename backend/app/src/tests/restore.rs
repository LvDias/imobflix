use sqlx::Row;

use super::*;

const KEEP: &str = include_str!("../../../../docs/ops/restore-keep.sql");
const COLUMNS: &str = "SELECT table_schema || '.' || table_name || ': ' \
     || string_agg(column_name, ' ' ORDER BY column_name COLLATE \"C\") \
     FROM information_schema.columns \
     WHERE table_schema IN ('auth', 'audit', 'billing', 'customers', 'finance', 'kernel') \
     AND table_name NOT LIKE '\\_%' \
     GROUP BY table_schema, table_name ORDER BY (table_schema || '.' || table_name) COLLATE \"C\"";

const LAST_WITH_ONE_ACCOUNT: i64 = 20261223200000;

pub(super) async fn migrate_to_one_account(pool: &PgPool) {
    shared_kernel::migrate(pool).await.unwrap();
    audit::migrate(pool).await.unwrap();
    let mut auth = sqlx::migrate!("../crates/auth/migrations");
    auth.create_schema("auth");
    auth.dangerous_set_table_name("auth._sqlx_migrations");
    auth.run_to(LAST_WITH_ONE_ACCOUNT, pool).await.unwrap();
    billing::migrate(pool).await.unwrap();
    customers::migrate(pool).await.unwrap();
    finance::migrate(pool).await.unwrap();
}

async fn run(pool: &PgPool, sql: &str) -> Vec<sqlx::postgres::PgRow> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn going_back_reopens_nothing_that_was_closed_since_the_backup(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let name = format!("restored_{}", Uuid::now_v7().simple());
    run(&pool, &format!("CREATE DATABASE {name}")).await;
    let options = (*pool.connect_options()).clone().database(&name);
    let restored = PgPoolOptions::new().connect_with(options).await.unwrap();
    migrate_to_one_account(&restored).await;
    for side in [&pool, &restored] {
        run(side, include_str!("restore/backup.sql")).await;
    }
    run(&pool, include_str!("restore/after.sql")).await;

    let lost = run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    let mut lost: Vec<String> = lost.iter().map(|row| row.get("lost")).collect();
    lost.sort();
    lost.dedup();
    let wrong = run(&restored, include_str!("restore/expected.sql")).await;
    let wrong: Vec<String> = wrong.iter().map(|row| row.get("what")).collect();
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;

    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(
        lost,
        [
            "account created after the backup",
            "customer edited after the backup",
            "customer of a membership that was lost",
            "deal left without anyone",
            "membership to invite again",
            "person signed up after the backup",
            "person taken out of a deal after the backup",
            "rule accepted by a membership that was lost",
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn every_column_was_considered_in_the_way_back(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let columns: Vec<String> = sqlx::query_scalar(COLUMNS).fetch_all(&pool).await.unwrap();
    let known: Vec<&str> = include_str!("restore/columns.txt").lines().collect();
    assert_eq!(
        columns, known,
        "decide what docs/ops/restore-keep.sql does with it, then update restore/columns.txt"
    );
}
