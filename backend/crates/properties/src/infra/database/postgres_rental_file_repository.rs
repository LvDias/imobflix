use async_trait::async_trait;
use shared_kernel::{FileType, OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::postgres_document_repository::hold_property;
use super::property_row::stored;
use super::write_door::{WriteDoor, lock_in_agency};
use crate::application::repositories::traits::{MAX_RENTAL_FILES, RentalFileRepository};
use crate::application::scope::Writer;
use crate::enterprise::entities::{RentalFile, RentalFileRecord};
use crate::enterprise::value_objects::RentalFileKind;

pub struct PostgresRentalFileRepository {
    pool: PgPool,
    door: WriteDoor,
}

impl PostgresRentalFileRepository {
    pub fn new(door: impl Into<WriteDoor>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
        }
    }
}

#[derive(sqlx::FromRow)]
struct RentalFileRow {
    id: Uuid,
    workspace_id: Uuid,
    property_id: Uuid,
    rental_id: Uuid,
    kind: String,
    file_name: String,
    storage_key: String,
    content_type: String,
    size_bytes: i64,
    sent_by_member_id: Uuid,
    created_at: OffsetDateTime,
}

impl TryFrom<RentalFileRow> for RentalFile {
    type Error = UseCaseError;

    fn try_from(row: RentalFileRow) -> Result<Self, UseCaseError> {
        let file_type = FileType::parse(&row.content_type);
        Ok(Self::restore(RentalFileRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            property_id: row.property_id,
            rental_id: row.rental_id,
            kind: stored("rental_files.kind", RentalFileKind::parse(&row.kind))?,
            file_name: row.file_name,
            storage_key: row.storage_key,
            file_type: stored("rental_files.content_type", file_type)?,
            size_bytes: row.size_bytes,
            sent_by_member_id: row.sent_by_member_id,
            created_at: row.created_at,
        }))
    }
}

/// The property first: the anonymization of a party and the removal of the rental wait there too.
async fn hold_room(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    file: &RentalFile,
) -> Result<(), UseCaseError> {
    let record = file.record();
    hold_property(conn, writer, record.property_id).await?;
    let is_closed: Option<bool> = sqlx::query_scalar(
        "SELECT anonymized_parties > 0 FROM properties.rentals \
         WHERE workspace_id = $1 AND property_id = $2 AND id = $3",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .bind(record.rental_id)
    .fetch_optional(&mut *conn)
    .await?;
    match is_closed {
        None => return Err(UseCaseError::NotFound("property rental")),
        Some(true) => {
            return Err(UseCaseError::Refused(
                "Os dados de uma pessoa desta locação foram apagados, e ela não recebe mais arquivos."
                    .into(),
            ));
        }
        Some(false) => {}
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.rental_files WHERE workspace_id = $1 AND rental_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.rental_id)
    .fetch_one(conn)
    .await?;
    if count >= MAX_RENTAL_FILES {
        return Err(UseCaseError::validation(
            "file",
            "Já são 50 arquivos nesta locação. Remova algum antes de enviar outro.",
        ));
    }
    Ok(())
}

#[async_trait]
impl RentalFileRepository for PostgresRentalFileRepository {
    async fn list(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Vec<RentalFile>, UseCaseError> {
        let rows: Vec<RentalFileRow> = sqlx::query_as(
            "SELECT f.id, f.workspace_id, r.property_id, f.rental_id, f.kind, f.file_name, \
             f.storage_key, f.content_type, f.size_bytes, f.sent_by_member_id, f.created_at \
             FROM properties.rental_files f JOIN properties.rentals r \
             ON r.workspace_id = f.workspace_id AND r.id = f.rental_id \
             WHERE f.workspace_id = $1 AND f.rental_id = $2 ORDER BY f.created_at DESC, f.id DESC",
        )
        .bind(workspace_id)
        .bind(rental_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn check_room(&self, writer: &Writer<'_>, file: &RentalFile) -> Result<(), UseCaseError> {
        let mut tx = self.door.open(writer.actor).await?;
        hold_room(&mut tx, writer, file).await?;
        tx.rollback().await?;
        Ok(())
    }

    async fn register(
        &self,
        writer: &Writer<'_>,
        file: &RentalFile,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = file.record();
        let mut tx = self.door.open(writer.actor).await?;
        hold_room(&mut tx, writer, file).await?;
        sqlx::query(
            "INSERT INTO properties.rental_files (id, workspace_id, rental_id, kind, file_name, \
             storage_key, content_type, size_bytes, sent_by_member_id, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.rental_id)
        .bind(record.kind.as_str())
        .bind(&record.file_name)
        .bind(&record.storage_key)
        .bind(record.file_type.as_str())
        .bind(record.size_bytes)
        .bind(record.sent_by_member_id)
        .bind(record.created_at)
        .execute(&mut *tx)
        .await?;
        tell_captor(&mut tx, writer, record.property_id, &[Told::Rental]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        writer: &Writer<'_>,
        file: &RentalFile,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = file.record();
        let mut tx = self.door.open(writer.actor).await?;
        lock_in_agency(&mut tx, writer, record.property_id).await?;
        let removed =
            sqlx::query("DELETE FROM properties.rental_files WHERE workspace_id = $1 AND id = $2")
                .bind(record.workspace_id)
                .bind(record.id)
                .execute(&mut *tx)
                .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("property rental file"));
        }
        tell_captor(&mut tx, writer, record.property_id, &[Told::Rental]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }
}
