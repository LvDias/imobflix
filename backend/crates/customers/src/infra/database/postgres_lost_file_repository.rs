use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure_package::request;
use crate::application::repositories::traits::{
    Departed, FileOfWhoLeft, FilesOfWhoLeft, Loss, LostFileRepository, LostReason, StoredFile,
};

pub struct PostgresLostFileRepository {
    pool: PgPool,
}

impl PostgresLostFileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct FileRow {
    document_id: Uuid,
    storage_key: Option<String>,
    sha256: Option<Vec<u8>>,
    original: Option<String>,
}

async fn read(
    conn: &mut PgConnection,
    departure_id: Uuid,
    contact_id: Uuid,
) -> Result<Option<FilesOfWhoLeft>, UseCaseError> {
    let found: Option<(Uuid, Uuid, bool, Option<i32>)> = sqlx::query_as(
        "SELECT k.id, k.workspace_id, k.arrived_at IS NOT NULL, cardinality(a.missing_files) \
         FROM customers.departure_packages k LEFT JOIN customers.arrivals a ON a.package_id = k.id \
         WHERE k.departure_id = $1 AND k.contact_id = $2",
    )
    .bind(departure_id)
    .bind(contact_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((package_id, workspace_id, has_arrived, missing)) = found else {
        return Ok(None);
    };
    let sql = if has_arrived {
        "SELECT t.id AS document_id, NULL::text AS storage_key, NULL::bytea AS sha256, t.storage_key AS original \
         FROM customers.departure_files l \
         JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
         JOIN customers.arrivals a ON a.package_id = k.id \
         JOIN customers.contact_documents t ON t.workspace_id = l.workspace_id AND t.id = l.document_id \
         WHERE k.id = $1 AND t.deleted_at IS NULL AND t.file_name = ANY (a.missing_files) ORDER BY t.id"
    } else {
        "SELECT f.document_id, f.storage_key, f.sha256, t.storage_key AS original \
         FROM customers.departure_package_files f LEFT JOIN customers.contact_documents t \
         ON t.workspace_id = f.workspace_id AND t.id = f.document_id AND t.deleted_at IS NULL \
         WHERE f.package_id = $1 ORDER BY f.document_id"
    };
    let files: Vec<FileRow> = sqlx::query_as(sql)
        .bind(package_id)
        .fetch_all(&mut *conn)
        .await?;
    let losses: Vec<(Uuid, Option<Uuid>, i32, OffsetDateTime)> = sqlx::query_as(
        "SELECT id, document_id, files, decided_at FROM customers.departure_losses \
         WHERE departure_id = $1 AND contact_id = $2 AND ended_at IS NULL ORDER BY id",
    )
    .bind(departure_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let files = files.into_iter().map(|row| FileOfWhoLeft {
        document_id: row.document_id,
        outside: row
            .storage_key
            .zip(row.sha256)
            .map(|(storage_key, sha256)| StoredFile {
                storage_key,
                sha256,
            }),
        original: row.original,
    });
    let losses = losses
        .into_iter()
        .map(|(id, document_id, files, decided_at)| Loss {
            id,
            document_id,
            files: files as usize,
            decided_at,
        });
    Ok(Some(FilesOfWhoLeft {
        departed: Departed {
            workspace_id,
            departure_id,
            contact_id,
        },
        arrived_without: has_arrived.then(|| missing.unwrap_or(0) as usize),
        files: files.collect(),
        losses: losses.collect(),
    }))
}

#[async_trait]
impl LostFileRepository for PostgresLostFileRepository {
    async fn read(
        &self,
        departure_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Option<FilesOfWhoLeft>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        read(&mut conn, departure_id, contact_id).await
    }

    async fn accept(
        &self,
        seen: &FilesOfWhoLeft,
        losses: &[Loss],
        reason: LostReason,
        decided_by: &str,
    ) -> Result<bool, UseCaseError> {
        let Departed {
            workspace_id,
            departure_id,
            contact_id,
        } = seen.departed;
        let mut tx = self.pool.begin().await?;
        // An arrival, a request to erase and the term wait here, or this waits for them.
        request::hold(&mut tx, seen.departed).await?;
        if read(&mut tx, departure_id, contact_id).await?.as_ref() != Some(seen) {
            return Ok(false);
        }
        for loss in losses {
            sqlx::query(
                "INSERT INTO customers.departure_losses (id, workspace_id, departure_id, contact_id, document_id, \
                 files, reason, decided_by, decided_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(loss.id)
            .bind(workspace_id)
            .bind(departure_id)
            .bind(contact_id)
            .bind(loss.document_id)
            .bind(loss.files as i32)
            .bind(reason.as_str())
            .bind(decided_by)
            .bind(loss.decided_at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn undo(&self, loss_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let found: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT workspace_id, departure_id, contact_id FROM customers.departure_losses WHERE id = $1",
        )
        .bind(loss_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((workspace_id, departure_id, contact_id)) = found else {
            return Ok(false);
        };
        let departed = Departed {
            workspace_id,
            departure_id,
            contact_id,
        };
        request::hold(&mut tx, departed).await?;
        let undone = sqlx::query(
            "UPDATE customers.departure_losses x SET ended_at = $2 WHERE x.id = $1 AND x.ended_at IS NULL \
             AND EXISTS (SELECT FROM customers.contacts c WHERE c.workspace_id = x.workspace_id \
             AND c.id = x.contact_id AND c.anonymized_at IS NULL)",
        )
        .bind(loss_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(undone.rows_affected() > 0)
    }
}
