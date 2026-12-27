//! What the customers need of the authorizations that a person gave, also in properties that they do
//! not own any more.

use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use sqlx::{AssertSqlSafe, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::super::catalogue_epoch;
use crate::enterprise::entities::property_code;

/// The properties that the person `$2` owns, and whether somebody else does too.
const OWNED: &str = "owned AS (SELECT o.property_id, EXISTS (SELECT 1 FROM properties.owners other \
     WHERE other.workspace_id = $1 AND other.property_id = o.property_id \
     AND other.contact_id <> $2) AS is_shared \
     FROM properties.owners o WHERE o.workspace_id = $1 AND o.contact_id = $2)";

/// The authorizations that the person `$2` gave. The ones not shared go with them, and the preview
/// and the erasure both ask it here.
const GIVEN: &str = "given AS (SELECT a.id, a.property_id, EXISTS (SELECT 1 \
     FROM properties.authorization_signers other WHERE other.workspace_id = $1 \
     AND other.authorization_id = a.id AND other.contact_id <> $2) AS is_shared \
     FROM properties.authorization_signers s JOIN properties.authorizations a \
     ON a.workspace_id = s.workspace_id AND a.id = s.authorization_id \
     WHERE s.workspace_id = $1 AND s.contact_id = $2)";

/// It may speak of the person and stays after they are anonymized, because others need it too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptFile {
    pub property_id: Uuid,
    pub code: String,
    /// The property was, and its files do not open.
    pub is_removed: bool,
    pub has_left: bool,
    /// The one of the document, or `authorization`.
    pub kind: String,
    /// Of the document, or of the authorization.
    pub id: Uuid,
    pub file_name: String,
}

/// The photos that stay in a property, only counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptPhotos {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
    pub has_left: bool,
    pub count: i64,
}

/// The authorizations of a property that the person gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationsGiven {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
    pub has_left: bool,
    pub ids: Vec<Uuid>,
    pub signed_files: i64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AllAuthorizationsGiven {
    /// Nobody else gave them, so they go with the person, whoever owns the property.
    pub erased: Vec<AuthorizationsGiven>,
    /// Somebody else gave them too.
    pub kept: Vec<AuthorizationsGiven>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct GivenAuthorization {
    #[sqlx(skip)]
    pub property_code: String,
    pub is_removed: bool,
    pub purpose: String,
    pub given_to: String,
    pub is_exclusive: bool,
    pub exclusive_until: Option<Date>,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub ended_on: Option<Date>,
    pub fee_cents: Option<i64>,
    pub fee_percentage: Option<Decimal>,
    /// Without the name of the file, which may have the one of somebody else.
    pub sent_at: Option<OffsetDateTime>,
}

#[derive(sqlx::FromRow)]
struct GivenRow {
    code_number: i32,
    #[sqlx(flatten)]
    data: GivenAuthorization,
}

/// By property. Nothing about another person who gave it, not even that there is one.
pub async fn export_given(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<GivenAuthorization>, UseCaseError> {
    let rows: Vec<GivenRow> = sqlx::query_as(
        "SELECT a.*, p.code_number, p.deleted_at IS NOT NULL AS is_removed \
         FROM properties.authorization_signers s JOIN properties.authorizations a \
         ON a.workspace_id = s.workspace_id AND a.id = s.authorization_id \
         JOIN properties.properties p ON p.workspace_id = a.workspace_id AND p.id = a.property_id \
         WHERE s.workspace_id = $1 AND s.contact_id = $2 \
         ORDER BY p.code_number, a.starts_on, a.created_at, a.id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let given = rows.into_iter().map(|row| GivenAuthorization {
        property_code: property_code(row.code_number),
        fee_percentage: row.data.fee_percentage.map(|fee| fee.normalize()),
        ..row.data
    });
    Ok(given.collect())
}

/// Every file, whatever its kind, of the properties that the person owns or gave an authorization for.
/// Not the ones erased with them: the authorizations that nobody else gave, and the files of a
/// property that nobody else owns.
pub async fn list_kept_files(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<KeptFile>, UseCaseError> {
    let rows: Vec<(Uuid, i32, bool, bool, String, Uuid, String)> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {OWNED}, \
         {GIVEN}, \
         files AS (SELECT a.property_id, 'authorization' AS kind, a.id, a.file_name \
         FROM properties.authorizations a WHERE a.workspace_id = $1 AND a.file_name IS NOT NULL \
         AND a.id NOT IN (SELECT id FROM given WHERE NOT is_shared) \
         UNION ALL SELECT d.property_id, d.kind, d.id, d.file_name \
         FROM properties.documents d WHERE d.workspace_id = $1 \
         AND d.property_id NOT IN (SELECT property_id FROM owned WHERE NOT is_shared)) \
         SELECT p.id, p.code_number, p.deleted_at IS NOT NULL, p.transferred_at IS NOT NULL, \
         files.kind, files.id, files.file_name \
         FROM files JOIN properties.properties p ON p.workspace_id = $1 AND p.id = files.property_id \
         WHERE p.id IN (SELECT property_id FROM owned UNION SELECT property_id FROM given) \
         ORDER BY p.code_number, files.kind, files.id"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let kept = rows.into_iter().map(
        |(property_id, code_number, is_removed, has_left, kind, id, file_name)| KeptFile {
            property_id,
            code: property_code(code_number),
            is_removed,
            has_left,
            kind,
            id,
            file_name,
        },
    );
    Ok(kept.collect())
}

/// Of the same properties as the files, without the ones that nobody else owns.
pub async fn count_kept_photos(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<KeptPhotos>, UseCaseError> {
    let rows: Vec<(Uuid, i32, bool, bool, i64)> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {OWNED}, \
         {GIVEN} \
         SELECT p.id, p.code_number, p.deleted_at IS NOT NULL, p.transferred_at IS NOT NULL, count(*) \
         FROM properties.properties p JOIN properties.photos ph \
         ON ph.workspace_id = p.workspace_id AND ph.property_id = p.id \
         WHERE p.workspace_id = $1 \
         AND p.id IN (SELECT property_id FROM owned UNION SELECT property_id FROM given) \
         AND p.id NOT IN (SELECT property_id FROM owned WHERE NOT is_shared) \
         GROUP BY p.id ORDER BY p.code_number"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let kept = rows
        .into_iter()
        .map(
            |(property_id, code_number, is_removed, has_left, count)| KeptPhotos {
                property_id,
                code: property_code(code_number),
                is_removed,
                has_left,
                count,
            },
        );
    Ok(kept.collect())
}

#[derive(sqlx::FromRow)]
struct GivenCountRow {
    is_shared: bool,
    property_id: Uuid,
    code_number: i32,
    is_removed: bool,
    has_left: bool,
    ids: Vec<Uuid>,
    signed_files: i64,
}

pub async fn count_given(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<AllAuthorizationsGiven, UseCaseError> {
    let rows: Vec<GivenCountRow> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {GIVEN} SELECT given.is_shared, p.id AS property_id, p.code_number, \
         p.deleted_at IS NOT NULL AS is_removed, p.transferred_at IS NOT NULL AS has_left, \
         array_agg(a.id ORDER BY a.id) AS ids, count(a.storage_key) AS signed_files \
         FROM given JOIN properties.authorizations a ON a.workspace_id = $1 AND a.id = given.id \
         JOIN properties.properties p ON p.workspace_id = $1 AND p.id = given.property_id \
         GROUP BY given.is_shared, p.id ORDER BY p.code_number"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let mut counts = AllAuthorizationsGiven::default();
    for row in rows {
        let of = if row.is_shared {
            &mut counts.kept
        } else {
            &mut counts.erased
        };
        of.push(AuthorizationsGiven {
            property_id: row.property_id,
            code: property_code(row.code_number),
            is_removed: row.is_removed,
            has_left: row.has_left,
            ids: row.ids,
            signed_files: row.signed_files,
        });
    }
    Ok(counts)
}

/// The same person counts once.
pub async fn move_signer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    [kept, removed]: [Uuid; 2],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "WITH gone AS (DELETE FROM properties.authorization_signers \
         WHERE workspace_id = $1 AND contact_id = $3 RETURNING authorization_id), \
         kept AS (INSERT INTO properties.authorization_signers \
         (workspace_id, authorization_id, contact_id) SELECT $1, authorization_id, $2 FROM gone \
         ON CONFLICT DO NOTHING) \
         UPDATE properties.authorizations SET version = version + 1 \
         WHERE workspace_id = $1 AND id IN (SELECT authorization_id FROM gone)",
    )
    .bind(workspace_id)
    .bind(kept)
    .bind(removed)
    .execute(conn)
    .await?;
    Ok(())
}

/// An authorization goes with the last person who gave it. Until then it is the proof of the
/// others, whoever owns the property now. The caller holds the properties. The answer is what was
/// erased, and its files.
pub async fn erase_signer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    emptied: &[Uuid],
) -> Result<(Vec<Uuid>, Vec<String>), UseCaseError> {
    let alone: Vec<(Uuid, Uuid)> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {GIVEN} SELECT id, property_id FROM given WHERE NOT is_shared"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let (alone, property_ids): (Vec<Uuid>, Vec<Uuid>) = alone.into_iter().unzip();
    catalogue_epoch::raise_replaced(conn, workspace_id, &property_ids).await?;
    let given: Vec<Uuid> = sqlx::query_scalar(
        "WITH gone AS (DELETE FROM properties.authorization_signers \
         WHERE workspace_id = $1 AND contact_id = $2 RETURNING authorization_id) \
         UPDATE properties.authorizations \
         SET anonymized_signers = anonymized_signers + 1, version = version + 1 \
         WHERE workspace_id = $1 AND id IN (SELECT authorization_id FROM gone) RETURNING id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM properties.authorization_events \
         WHERE workspace_id = $1 AND authorization_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&alone)
    .execute(&mut *conn)
    .await?;
    let keys: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM properties.authorizations WHERE workspace_id = $1 AND id = ANY ($2) \
         RETURNING storage_key",
    )
    .bind(workspace_id)
    .bind(&alone)
    .fetch_all(&mut *conn)
    .await?;
    catalogue_epoch::raise_replaced(conn, workspace_id, &property_ids).await?;
    // The name may have the one of who left.
    sqlx::query(
        "UPDATE properties.authorizations SET version = version + 1, \
         file_name = $4 || coalesce(substring(storage_key FROM '\\.[a-z]+$'), '') \
         WHERE workspace_id = $1 AND (id = ANY ($2) OR property_id = ANY ($3)) \
         AND file_name IS NOT NULL",
    )
    .bind(workspace_id)
    .bind(&given)
    .bind(emptied)
    .bind("Autorização assinada")
    .execute(conn)
    .await?;
    Ok((alone, keys.into_iter().flatten().collect()))
}
