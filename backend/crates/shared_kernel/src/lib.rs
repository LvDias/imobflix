pub mod actor;
pub mod audit_changes;
pub mod audit_entry;
pub mod channel;
pub mod clock;
pub mod error;
pub mod outbox;
pub mod pagination;
pub mod storage;

pub use actor::{Actor, SignedInUser};
pub use audit_changes::AuditChanges;
pub use audit_entry::{AUDIT_RECORDED, AuditEntry};
pub use channel::Channel;
pub use error::{ErrorBody, ErrorDetail, UseCaseError};
pub use outbox::{OutboxEvent, WORKSPACE_CREATED};
pub use pagination::{PageMeta, PageRequest};
pub use storage::{InMemoryStorage, S3Config, S3Storage, Storage};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("kernel");
    migrator.dangerous_set_table_name("kernel._sqlx_migrations");
    migrator.run(pool).await
}
