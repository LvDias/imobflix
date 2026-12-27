use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::{FileType, OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::property_row::stored;
use super::write_door::{WriteDoor, lock_property};
use crate::application::repositories::traits::{DocumentRepository, MAX_DOCUMENTS};
use crate::application::scope::Writer;
use crate::enterprise::entities::{Document, DocumentRecord};
use crate::enterprise::value_objects::DocumentKind;

pub struct PostgresDocumentRepository {
    pool: PgPool,
    door: WriteDoor,
}

impl PostgresDocumentRepository {
    pub fn new(door: impl Into<WriteDoor>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DocumentRow {
    id: Uuid,
    workspace_id: Uuid,
    property_id: Uuid,
    kind: String,
    file_name: String,
    storage_key: String,
    content_type: String,
    size_bytes: i64,
    sent_by_member_id: Uuid,
    created_at: OffsetDateTime,
}

impl TryFrom<DocumentRow> for Document {
    type Error = UseCaseError;

    fn try_from(row: DocumentRow) -> Result<Self, UseCaseError> {
        Ok(Self::restore(DocumentRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            property_id: row.property_id,
            kind: stored("documents.kind", DocumentKind::parse(&row.kind))?,
            file_name: row.file_name,
            storage_key: row.storage_key,
            file_type: stored("documents.content_type", FileType::parse(&row.content_type))?,
            size_bytes: row.size_bytes,
            sent_by_member_id: row.sent_by_member_id,
            created_at: row.created_at,
        }))
    }
}

pub async fn hold_property(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    match lock_property(conn, writer, property_id).await?.is_closed {
        true => Err(UseCaseError::Refused(
            "Este imóvel foi removido ou ficou sem os dados do proprietário e não recebe mais arquivos nem autorização."
                .into(),
        )),
        false => Ok(()),
    }
}

pub async fn find_property(
    pool: &PgPool,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    let is_here: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND transferred_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_one(pool)
    .await?;
    match is_here {
        true => Ok(()),
        false => Err(UseCaseError::NotFound("property")),
    }
}

async fn hold_room(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    document: &Document,
) -> Result<(), UseCaseError> {
    let record = document.record();
    hold_property(conn, writer, record.property_id).await?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.documents WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .fetch_one(conn)
    .await?;
    if count >= MAX_DOCUMENTS {
        return Err(UseCaseError::validation(
            "file",
            "Já são 50 arquivos neste imóvel. Remova algum antes de enviar outro.",
        ));
    }
    Ok(())
}

#[async_trait]
impl DocumentRepository for PostgresDocumentRepository {
    async fn list(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Document>, UseCaseError> {
        find_property(&self.pool, workspace_id, property_id).await?;
        let rows: Vec<DocumentRow> = sqlx::query_as(
            "SELECT id, workspace_id, property_id, kind, file_name, storage_key, content_type, \
             size_bytes, sent_by_member_id, created_at FROM properties.documents \
             WHERE workspace_id = $1 AND property_id = $2 ORDER BY created_at DESC, id DESC",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn check_room(
        &self,
        writer: &Writer<'_>,
        document: &Document,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.door.open(writer.actor).await?;
        hold_room(&mut tx, writer, document).await?;
        tx.rollback().await?;
        Ok(())
    }

    async fn register(
        &self,
        writer: &Writer<'_>,
        document: &Document,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = document.record();
        let mut tx = self.door.open(writer.actor).await?;
        hold_room(&mut tx, writer, document).await?;
        sqlx::query(
            "INSERT INTO properties.documents (id, workspace_id, property_id, kind, file_name, \
             storage_key, content_type, size_bytes, sent_by_member_id, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.property_id)
        .bind(record.kind.as_str())
        .bind(&record.file_name)
        .bind(&record.storage_key)
        .bind(record.file_type.as_str())
        .bind(record.size_bytes)
        .bind(record.sent_by_member_id)
        .bind(record.created_at)
        .execute(&mut *tx)
        .await?;
        tell_captor(&mut tx, writer, record.property_id, &[Told::Files]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        writer: &Writer<'_>,
        document: &Document,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = document.record();
        let mut tx = self.door.open(writer.actor).await?;
        hold_property(&mut tx, writer, record.property_id).await?;
        let removed =
            sqlx::query("DELETE FROM properties.documents WHERE workspace_id = $1 AND id = $2")
                .bind(record.workspace_id)
                .bind(record.id)
                .execute(&mut *tx)
                .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("property document"));
        }
        tell_captor(&mut tx, writer, record.property_id, &[Told::Files]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        // A first property may have been on its way, with files and no line yet.
        let ids = sqlx::query_scalar(
            "SELECT workspace_id FROM properties.code_counters \
             UNION SELECT workspace_id FROM properties.properties \
             UNION SELECT workspace_id FROM properties.developments",
        );
        Ok(ids.fetch_all(&self.pool).await?)
    }

    async fn keys_in_use(&self, workspace_id: Uuid) -> Result<HashSet<String>, UseCaseError> {
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT storage_key FROM properties.documents WHERE workspace_id = $1 UNION ALL \
             SELECT storage_key FROM properties.authorizations \
             WHERE workspace_id = $1 AND storage_key IS NOT NULL UNION ALL \
             SELECT storage_key FROM properties.rental_files WHERE workspace_id = $1 UNION ALL \
             SELECT storage_key FROM properties.development_files WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(keys.into_iter().collect())
    }
}
