mod application;
mod context;
mod enterprise;
mod infra;

pub use application::members::{AssistantMember, AssistantMembers};
pub use context::{AssistantConfig, AssistantContext, Workspaces};
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("assistant");
    migrator.dangerous_set_table_name("assistant._sqlx_migrations");
    migrator.run(pool).await
}
