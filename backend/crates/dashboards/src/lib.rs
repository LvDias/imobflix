mod application;
mod context;
mod enterprise;
mod infra;

pub use application::members::DashboardMembers;
pub use application::numbers::{
    Ask, Counted, CreditCard, Invoice, InvoiceStatus, NumberReader, Reading, ReadingLimit,
    ReadingRow,
};
pub use context::DashboardsContext;
pub use enterprise::entities::{Card, CardData, Dashboard, StoredCard};
pub use enterprise::value_objects::{Grouping, Measure, Source, Span};
pub use infra::database::dashboards_of;
pub use infra::http::{ApiDoc, numbers_router, router};
pub use infra::jobs::{clean_up, erase_of_who_left};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("dashboards");
    migrator.dangerous_set_table_name("dashboards._sqlx_migrations");
    migrator.run(pool).await
}
