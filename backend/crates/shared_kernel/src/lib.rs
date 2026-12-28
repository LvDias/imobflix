pub mod actor;
pub mod audit_changes;
pub mod audit_entry;
pub mod channel;
pub mod client_ip;
pub mod clock;
pub mod document;
pub mod encryption;
pub mod error;
pub mod file_preview;
pub mod outbox;
pub mod pagination;
pub mod pasted_text;
pub mod sheet;
pub mod storage;
pub mod uploaded_file;

pub use actor::{Actor, ActorRefusal, SignedInUser};
pub use audit_changes::AuditChanges;
pub use audit_entry::{AuditAction, AuditEntry, FINANCE_ENTITY_PREFIX};
pub use channel::Channel;
pub use client_ip::ClientIp;
pub use document::{Document, DocumentType};
pub use encryption::Encryption;
pub use error::{ErrorBody, ErrorDetail, UseCaseError};
pub use file_preview::FilePreview;
pub use outbox::{
    AUDIT_RECORDED, DEAL_CLOSED, DEAL_REOPENED, OutboxEvent, PROPERTY_CAPTOR_TOLD,
    PROPERTY_OFFER_ACCESS_ENDED, PROPERTY_OFFER_CLOSED, RENTAL_FEE_CHANGED, RENTAL_FEE_RECORDED,
    WORKSPACE_CREATED,
};
pub use pagination::{PageMeta, PageRequest};
pub use pasted_text::{pasted_line, without_invisible};
pub use sheet::{Cell, SheetPage, csv_heading, csv_line};
pub use storage::{InMemoryStorage, OpenedFile, S3Config, S3Storage, Storage};
pub use uploaded_file::{
    FileType, HEIC_REFUSED, MAX_FILE_BYTES, UploadedFile, file_name_of_headers, is_heic,
};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("kernel");
    migrator.dangerous_set_table_name("kernel._sqlx_migrations");
    migrator.run(pool).await
}
