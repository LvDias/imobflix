//! The files that a property lost on its way to the broker who left, which the operation goes on without (ADR 0004).

use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::copy::{PropertyToCopy, people_to_copy, read_files};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPropertyFile {
    pub kind: String,
    pub file_id: Uuid,
    pub width: Option<i32>,
    /// The key and the hash in the package. None: it has no package yet.
    pub outside: Option<(String, Vec<u8>)>,
    /// The key in the folder of the agency, and the hash of when it was sent, of a photo.
    pub original: Option<(String, Option<Vec<u8>>)>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PropertyLoss {
    pub id: Uuid,
    pub file_id: Uuid,
    pub decided_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesOfProperty {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub property_id: Uuid,
    /// With a package, only what still waits in it.
    pub files: Vec<StoredPropertyFile>,
    /// The ones not ended, also before they hold.
    pub losses: Vec<PropertyLoss>,
}

#[derive(sqlx::FromRow)]
struct PackedKey {
    kind: String,
    of_id: Uuid,
    width: Option<i32>,
    storage_key: String,
    sha256: Vec<u8>,
}

/// None: it did not leave in this departure.
pub async fn files_of_property(
    conn: &mut PgConnection,
    departure_id: Uuid,
    property_id: Uuid,
) -> Result<Option<FilesOfProperty>, UseCaseError> {
    // A restore may lose the property in the account it left, and keep the package.
    let left: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT o.workspace_id, k.id FROM (SELECT workspace_id FROM properties.departure_properties \
         WHERE departure_id = $1 AND property_id = $2 AND left_at IS NOT NULL \
         UNION SELECT workspace_id FROM properties.departure_packages WHERE departure_id = $1 AND property_id = $2) AS o \
         LEFT JOIN properties.departure_packages k ON k.workspace_id = o.workspace_id AND k.property_id = $2",
    )
    .bind(departure_id)
    .bind(property_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((workspace_id, package_id)) = left else {
        return Ok(None);
    };
    let property = PropertyToCopy {
        workspace_id,
        departure_id,
        property_id,
        has_rental_in_force: false,
    };
    let people = people_to_copy(&mut *conn, workspace_id, property_id).await?;
    let everyone: Vec<Uuid> = people.into_iter().map(|(id, _)| id).collect();
    let originals = read_files(&mut *conn, &property, &everyone).await?;
    let originals = originals.iter().map(|row| row.file(&[]));
    let originals = originals.filter_map(|file| {
        Some(StoredPropertyFile {
            kind: file.kind,
            file_id: file.of_id,
            width: file.width,
            outside: None,
            original: Some((file.storage_key?, file.sha256)),
        })
    });
    let mut files: Vec<StoredPropertyFile> = originals.collect();
    if let Some(package_id) = package_id {
        let packed: Vec<PackedKey> = sqlx::query_as(
            "SELECT kind, of_id, width, storage_key, sha256 FROM properties.departure_package_files \
             WHERE package_id = $1 AND storage_key IS NOT NULL ORDER BY kind, of_id, width",
        )
        .bind(package_id)
        .fetch_all(&mut *conn)
        .await?;
        let with_original = packed.into_iter().map(|row| {
            let is_same = |file: &&StoredPropertyFile| {
                (&file.kind, file.file_id, file.width) == (&row.kind, row.of_id, row.width)
            };
            StoredPropertyFile {
                original: files
                    .iter()
                    .find(is_same)
                    .and_then(|file| file.original.clone()),
                outside: Some((row.storage_key, row.sha256)),
                file_id: row.of_id,
                width: row.width,
                kind: row.kind,
            }
        });
        files = with_original.collect();
    }
    let losses = sqlx::query_as(
        "SELECT id, file_id, decided_at FROM properties.departure_losses \
         WHERE workspace_id = $1 AND departure_id = $2 AND property_id = $3 AND ended_at IS NULL ORDER BY id",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(property_id)
    .fetch_all(conn)
    .await?;
    Ok(Some(FilesOfProperty {
        workspace_id,
        departure_id,
        property_id,
        files,
        losses,
    }))
}

/// False: something changed since `seen` was read. It erases nothing.
pub async fn accept_losses(
    conn: &mut PgConnection,
    seen: &FilesOfProperty,
    losses: &[PropertyLoss],
    reason: &str,
    decided_by: &str,
) -> Result<bool, UseCaseError> {
    // The copy holds the first one, and the arrival the second.
    for held in [
        "SELECT FROM properties.properties WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        "SELECT FROM properties.departure_packages WHERE workspace_id = $1 AND property_id = $2 FOR UPDATE",
    ] {
        sqlx::query(held)
            .bind(seen.workspace_id)
            .bind(seen.property_id)
            .execute(&mut *conn)
            .await?;
    }
    let now_there = files_of_property(&mut *conn, seen.departure_id, seen.property_id).await?;
    if now_there.as_ref() != Some(seen) {
        return Ok(false);
    }
    for loss in losses {
        sqlx::query(
            "INSERT INTO properties.departure_losses (id, workspace_id, departure_id, property_id, file_id, reason, \
             decided_by, decided_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(loss.id)
        .bind(seen.workspace_id)
        .bind(seen.departure_id)
        .bind(seen.property_id)
        .bind(loss.file_id)
        .bind(reason)
        .bind(decided_by)
        .bind(loss.decided_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(true)
}

/// False: it does not exist, or it ended.
pub async fn undo_loss(
    conn: &mut PgConnection,
    loss_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let undone = sqlx::query(
        "UPDATE properties.departure_losses SET ended_at = $2 WHERE id = $1 AND ended_at IS NULL",
    )
    .bind(loss_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(undone.rows_affected() > 0)
}

/// The files that a copy may go without: what was decided until then already holds.
pub(super) async fn given_up(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    decided_until: OffsetDateTime,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT file_id FROM properties.departure_losses WHERE workspace_id = $1 AND departure_id = $2 \
         AND property_id = $3 AND ended_at IS NULL AND decided_at <= $4",
    )
    .bind(property.workspace_id)
    .bind(property.departure_id)
    .bind(property.property_id)
    .bind(decided_until)
    .fetch_all(conn)
    .await?)
}

/// The caller did not find the file of a package, or found another one in its place. True: that was decided, and from
/// now on only its line is there.
pub async fn give_up_file(
    conn: &mut PgConnection,
    package_file_id: Uuid,
    decided_until: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    sqlx::query(
        "SELECT FROM properties.departure_packages WHERE id = \
         (SELECT package_id FROM properties.departure_package_files WHERE id = $1) FOR UPDATE",
    )
    .bind(package_file_id)
    .execute(&mut *conn)
    .await?;
    let given_up = sqlx::query(
        "UPDATE properties.departure_package_files f SET storage_key = NULL, sha256 = NULL, size_bytes = NULL \
         FROM properties.departure_packages k, properties.departure_losses l WHERE f.id = $1 AND k.id = f.package_id \
         AND l.workspace_id = k.workspace_id AND l.departure_id = k.departure_id AND l.property_id = k.property_id \
         AND l.file_id = f.of_id AND l.ended_at IS NULL AND l.decided_at <= $2",
    )
    .bind(package_file_id)
    .bind(decided_until)
    .execute(&mut *conn)
    .await?;
    if given_up.rows_affected() == 0 {
        return Ok(false);
    }
    let package_id: Uuid = sqlx::query_scalar(
        "SELECT package_id FROM properties.departure_package_files WHERE id = $1",
    )
    .bind(package_file_id)
    .fetch_one(&mut *conn)
    .await?;
    end_losses(conn, package_id, now).await?;
    Ok(true)
}

/// The property was copied. A file that came back is in the package, and losing it there is another loss.
pub(super) async fn end_every_loss(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.departure_losses SET ended_at = $3 \
         WHERE workspace_id = $1 AND property_id = $2 AND ended_at IS NULL",
    )
    .bind(property.workspace_id)
    .bind(property.property_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Of what no longer waits in the package, so that a decision never covers another loss.
pub(super) async fn end_losses(
    conn: &mut PgConnection,
    package_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.departure_losses l SET ended_at = $2 FROM properties.departure_packages k \
         WHERE k.id = $1 AND l.workspace_id = k.workspace_id AND l.property_id = k.property_id AND l.ended_at IS NULL \
         AND NOT coalesce((SELECT bool_and(f.storage_key IS NOT NULL) FROM properties.departure_package_files f \
         WHERE f.package_id = k.id AND f.of_id = l.file_id), false)",
    )
    .bind(package_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}
