mod application;
mod context;
mod enterprise;
mod infra;

pub use application::ports::{Limit, Limits, Member, MemberDirectory, SiteFormLimits};
pub use context::CustomersContext;
pub use infra::database::{
    NamedDeal, RecordAccess, RecordIds, RecordLock, deal_names, lock_records, record_access,
};
pub use infra::http::{ApiDoc, router};
pub use infra::jobs::clean_up;

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("customers");
    migrator.dangerous_set_table_name("customers._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
