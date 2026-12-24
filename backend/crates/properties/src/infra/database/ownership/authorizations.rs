//! What the customers need of the authorizations that a person gave, also in properties that they do
//! not own any more.

use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::property_code;

/// It speaks of the person and stays after they are anonymized, because others need it too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptFile {
    pub property_id: Uuid,
    pub code: String,
    /// `registry_record`, `property_tax` or `authorization`.
    pub kind: String,
    /// Of the document, or of the authorization.
    pub id: Uuid,
    pub file_name: String,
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
    pub file_name: Option<String>,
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

/// The signed ones that somebody else gave too, and the ones of the properties with another owner.
pub async fn list_kept_files(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<KeptFile>, UseCaseError> {
    let rows: Vec<(Uuid, i32, String, Uuid, String)> = sqlx::query_as(
        "SELECT p.id, p.code_number, file.kind, file.id, file.file_name FROM (\
         SELECT a.property_id, 'authorization' AS kind, a.id, a.file_name \
         FROM properties.authorizations a JOIN properties.authorization_signers s \
         ON s.workspace_id = a.workspace_id AND s.authorization_id = a.id AND s.contact_id = $2 \
         WHERE a.workspace_id = $1 AND a.file_name IS NOT NULL \
         AND EXISTS (SELECT 1 FROM properties.authorization_signers other \
         WHERE other.workspace_id = a.workspace_id AND other.authorization_id = a.id \
         AND other.contact_id <> $2) \
         UNION ALL SELECT d.property_id, d.kind, d.id, d.file_name \
         FROM properties.documents d JOIN properties.owners o \
         ON o.workspace_id = d.workspace_id AND o.property_id = d.property_id AND o.contact_id = $2 \
         WHERE d.workspace_id = $1 AND d.kind IN ('registry_record', 'property_tax') \
         AND EXISTS (SELECT 1 FROM properties.owners other \
         WHERE other.workspace_id = d.workspace_id AND other.property_id = d.property_id \
         AND other.contact_id <> $2)) file \
         JOIN properties.properties p ON p.workspace_id = $1 AND p.id = file.property_id \
         ORDER BY p.code_number, file.kind, file.id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let kept = rows
        .into_iter()
        .map(|(property_id, code_number, kind, id, file_name)| KeptFile {
            property_id,
            code: property_code(code_number),
            kind,
            id,
            file_name,
        });
    Ok(kept.collect())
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
/// others, whoever owns the property now.
pub async fn erase_signer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<String>, UseCaseError> {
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
    let alone: Vec<Uuid> = sqlx::query_scalar(
        "SELECT given.id FROM unnest($2::uuid[]) AS given (id) WHERE NOT EXISTS (\
         SELECT 1 FROM properties.authorization_signers s \
         WHERE s.workspace_id = $1 AND s.authorization_id = given.id)",
    )
    .bind(workspace_id)
    .bind(&given)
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
    .fetch_all(conn)
    .await?;
    Ok(keys.into_iter().flatten().collect())
}
