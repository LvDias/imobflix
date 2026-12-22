#![allow(dead_code, unused_imports)]

mod application;
mod context;
mod enterprise;
mod infra;

pub use application::ports::{FinanceMember, FinanceMembers};
pub use context::FinanceContext;
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("finance");
    migrator.dangerous_set_table_name("finance._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod source_rules;
#[cfg(test)]
mod test_support;
