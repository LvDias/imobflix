mod application;
mod enterprise;
mod infra;

pub use infra::events::AuditRecordedConsumer;
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("audit");
    migrator.dangerous_set_table_name("audit._sqlx_migrations");
    migrator.run(pool).await
}
