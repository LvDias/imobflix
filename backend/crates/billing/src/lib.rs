mod application;
mod enterprise;
mod infra;

pub use enterprise::value_objects::UsageMetric;
pub use infra::events::{UsageConsumer, WORKSPACE_CREATED, WorkspaceCreatedConsumer};
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("billing");
    migrator.dangerous_set_table_name("billing._sqlx_migrations");
    migrator.run(pool).await
}
