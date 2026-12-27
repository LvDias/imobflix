use async_trait::async_trait;
use shared_kernel::{FileType, OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_photo_repository::lock_development;
use super::property_row::stored;
use crate::application::repositories::traits::{DevelopmentFileRepository, MAX_DEVELOPMENT_FILES};
use crate::enterprise::entities::{DevelopmentFile, DevelopmentFileRecord};
use crate::enterprise::value_objects::DevelopmentFileKind;

pub struct PostgresDevelopmentFileRepository {
    pool: PgPool,
}

impl PostgresDevelopmentFileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct DevelopmentFileRow {
    id: Uuid,
    workspace_id: Uuid,
    development_id: Uuid,
    kind: String,
    file_name: String,
    storage_key: String,
    content_type: String,
    size_bytes: i64,
    sent_by_member_id: Uuid,
    created_at: OffsetDateTime,
}

impl TryFrom<DevelopmentFileRow> for DevelopmentFile {
    type Error = UseCaseError;

    fn try_from(row: DevelopmentFileRow) -> Result<Self, UseCaseError> {
        let kind = DevelopmentFileKind::parse(&row.kind);
        let file_type = FileType::parse(&row.content_type);
        Ok(Self::restore(DevelopmentFileRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            development_id: row.development_id,
            kind: stored("development_files.kind", kind)?,
            file_name: row.file_name,
            storage_key: row.storage_key,
            file_type: stored("development_files.content_type", file_type)?,
            size_bytes: row.size_bytes,
            sent_by_member_id: row.sent_by_member_id,
            created_at: row.created_at,
        }))
    }
}

async fn hold(conn: &mut PgConnection, file: &DevelopmentFile) -> Result<(), UseCaseError> {
    let record = file.record();
    match lock_development(conn, record.workspace_id, record.development_id).await? {
        None => Err(UseCaseError::NotFound("development")),
        Some((_, true)) => Err(UseCaseError::Refused(
            "Este empreendimento foi removido e não recebe mais arquivos.".into(),
        )),
        Some((_, false)) => Ok(()),
    }
}

async fn hold_room(conn: &mut PgConnection, file: &DevelopmentFile) -> Result<(), UseCaseError> {
    hold(conn, file).await?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.development_files \
         WHERE workspace_id = $1 AND development_id = $2",
    )
    .bind(file.record().workspace_id)
    .bind(file.record().development_id)
    .fetch_one(conn)
    .await?;
    if count >= MAX_DEVELOPMENT_FILES {
        return Err(UseCaseError::validation(
            "file",
            "Já são 50 arquivos neste empreendimento. Remova algum antes de enviar outro.",
        ));
    }
    Ok(())
}

#[async_trait]
impl DevelopmentFileRepository for PostgresDevelopmentFileRepository {
    async fn list(
        &self,
        workspace_id: Uuid,
        development_id: Uuid,
    ) -> Result<Vec<DevelopmentFile>, UseCaseError> {
        let is_here: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.developments \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL)",
        )
        .bind(workspace_id)
        .bind(development_id)
        .fetch_one(&self.pool)
        .await?;
        if !is_here {
            return Err(UseCaseError::NotFound("development"));
        }
        let rows: Vec<DevelopmentFileRow> = sqlx::query_as(
            "SELECT id, workspace_id, development_id, kind, file_name, storage_key, content_type, \
             size_bytes, sent_by_member_id, created_at FROM properties.development_files \
             WHERE workspace_id = $1 AND development_id = $2 ORDER BY created_at DESC, id DESC",
        )
        .bind(workspace_id)
        .bind(development_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn check_room(&self, file: &DevelopmentFile) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold_room(&mut tx, file).await?;
        tx.rollback().await?;
        Ok(())
    }

    async fn register(
        &self,
        file: &DevelopmentFile,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = file.record();
        let mut tx = self.pool.begin().await?;
        hold_room(&mut tx, file).await?;
        sqlx::query(
            "INSERT INTO properties.development_files (id, workspace_id, development_id, kind, \
             file_name, storage_key, content_type, size_bytes, sent_by_member_id, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.development_id)
        .bind(record.kind.as_str())
        .bind(&record.file_name)
        .bind(&record.storage_key)
        .bind(record.file_type.as_str())
        .bind(record.size_bytes)
        .bind(record.sent_by_member_id)
        .bind(record.created_at)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(&self, file: &DevelopmentFile, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let record = file.record();
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, file).await?;
        let removed = sqlx::query(
            "DELETE FROM properties.development_files WHERE workspace_id = $1 AND id = $2",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("development file"));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }
}
