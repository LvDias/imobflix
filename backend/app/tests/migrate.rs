//! Runs the program itself, because what it prints and the code it ends with are what is tested.
#![cfg(test)]

use std::process::Command;

use sqlx::{ConnectOptions, PgPool};

/// The unique index of this one is on the document of the customers.
const OWNERSHIP: i64 = 20261223180000;
const DOCUMENT: &str = "98765432100";

#[sqlx::test(migrations = false)]
async fn a_failed_migration_never_prints_a_value_of_a_row(pool: PgPool) {
    let mut migrator = sqlx::migrate!("../crates/customers/migrations");
    migrator.create_schema("customers");
    migrator.dangerous_set_table_name("customers._sqlx_migrations");
    migrator.run_to(OWNERSHIP - 1, &pool).await.unwrap();
    sqlx::raw_sql("DROP INDEX customers.contacts_document_unique")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, document_type, document, profiles, \
         first_contact_on, legal_basis, version, created_at, updated_at) \
         SELECT gen_random_uuid(), '00000000-0000-0000-0000-000000000001', 'person', 'Cliente', '', 'cpf', $1, '{}', \
         current_date, 'pre_contract', 1, now(), now() FROM generate_series(1, 2)",
    )
    .bind(DOCUMENT)
    .execute(&pool)
    .await
    .unwrap();

    let ended = Command::new(env!("CARGO_BIN_EXE_app"))
        .arg("migrate")
        .env_clear()
        .env(
            "MIGRATION_DATABASE_URL",
            pool.connect_options().to_url_lossy().as_str(),
        )
        .output()
        .unwrap();

    let printed = [ended.stdout, ended.stderr].concat();
    let printed = String::from_utf8(printed).unwrap();
    assert_eq!(ended.status.code(), Some(1), "{printed}");
    assert!(printed.contains(&OWNERSHIP.to_string()), "{printed}");
    assert!(
        printed.contains("could not create unique index"),
        "{printed}"
    );
    assert!(!printed.contains(DOCUMENT), "{printed}");
}
