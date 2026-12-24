//! What the customers need of the properties a person owns, inside their transaction (ADR 0004).
//! They hold the contact, and the deals when they need them; here the properties are locked by id.

use shared_kernel::{Encryption, UseCaseError};
use sqlx::{AssertSqlSafe, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::photo_row::{self, PhotoRow};
use super::postgres_property_repository::insert_event;
use super::postgres_registry_number_repository::context;
use super::property_row::{DATA_COLUMNS, PropertyRow, bind_data, columns, placeholders};
use crate::application::repositories::traits::StoredProperty;
use crate::enterprise::entities::{Photo, property_code};
use crate::enterprise::value_objects::{HistoryKind, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_removed: bool,
    pub has_other_owners: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct OwnedPropertyData {
    #[sqlx(skip)]
    pub code: String,
    #[sqlx(skip)]
    pub registry_number: Option<String>,
    pub linked_at: OffsetDateTime,
    pub is_removed: bool,
    pub title: String,
    pub status: String,
    pub purpose: String,
    pub category: String,
    pub state: String,
    pub city: String,
    pub district: String,
    pub zip_code: Option<String>,
    pub street: Option<String>,
    pub street_number: Option<String>,
    pub complement: Option<String>,
    pub block: Option<String>,
    pub unit: Option<String>,
    pub condominium_name: Option<String>,
    pub reference_points: Vec<String>,
    pub sale_price_cents: Option<i64>,
    pub rent_cents: Option<i64>,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub property_tax_period: Option<String>,
    pub description: Option<String>,
    pub private_notes: Option<String>,
}

#[derive(sqlx::FromRow)]
struct OwnedRow {
    id: Uuid,
    code_number: i32,
    registry_number: Option<Vec<u8>>,
    #[sqlx(flatten)]
    data: OwnedPropertyData,
}

/// Without the removed ones.
pub async fn owns_any(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.owners o JOIN properties.properties p \
         ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 AND p.deleted_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(conn)
    .await?)
}

/// The removed ones too, by code.
pub async fn list_owned(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<OwnedProperty>, UseCaseError> {
    let rows: Vec<(Uuid, i32, String, bool, bool)> = sqlx::query_as(
        "SELECT p.id, p.code_number, p.title, p.deleted_at IS NOT NULL, \
         EXISTS (SELECT 1 FROM properties.owners other WHERE other.workspace_id = p.workspace_id \
         AND other.property_id = p.id AND other.contact_id <> $2) \
         FROM properties.owners o JOIN properties.properties p \
         ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 ORDER BY p.code_number",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let owned = rows
        .into_iter()
        .map(
            |(id, code_number, title, is_removed, has_other_owners)| OwnedProperty {
                id,
                code: property_code(code_number),
                title,
                is_removed,
                has_other_owners,
            },
        );
    Ok(owned.collect())
}

/// The removed ones too, by code. Nothing about another owner, not even that there is one.
pub async fn export_owned(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<OwnedPropertyData>, UseCaseError> {
    let rows: Vec<OwnedRow> = sqlx::query_as(
        "SELECT p.*, p.deleted_at IS NOT NULL AS is_removed, o.linked_at \
         FROM properties.owners o JOIN properties.properties p \
         ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 ORDER BY p.code_number",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            let decrypt = |number: Vec<u8>| encryption.decrypt(&context(row.id), &number);
            Ok(OwnedPropertyData {
                code: property_code(row.code_number),
                registry_number: row.registry_number.map(decrypt).transpose()?,
                ..row.data
            })
        })
        .collect()
}

/// Also the ones that the person authorized and does not own any more. Nobody can become an owner,
/// or give an authorization, meanwhile, because the caller holds the contact.
async fn lock_owned(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.properties p WHERE p.workspace_id = $1 \
         AND (EXISTS (SELECT 1 FROM properties.owners o WHERE o.workspace_id = p.workspace_id \
         AND o.property_id = p.id AND o.contact_id = $2) \
         OR EXISTS (SELECT 1 FROM properties.authorizations a JOIN properties.authorization_signers s \
         ON s.workspace_id = a.workspace_id AND s.authorization_id = a.id \
         WHERE a.workspace_id = p.workspace_id AND a.property_id = p.id AND s.contact_id = $2)) \
         ORDER BY p.id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(conn)
    .await?;
    Ok(())
}

async fn advance(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.properties SET version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(ids)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// What the merged customer owned, and authorized, becomes of the one that stays.
pub async fn move_owner(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    [kept, removed]: [Uuid; 2],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    lock_owned(conn, workspace_id, removed).await?;
    let moved: Vec<Uuid> = sqlx::query_scalar(
        "WITH gone AS (DELETE FROM properties.owners WHERE workspace_id = $1 AND contact_id = $3 \
         RETURNING property_id, linked_by_member_id, linked_at), \
         kept AS (INSERT INTO properties.owners \
         (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
         SELECT $1, property_id, $2, linked_by_member_id, linked_at FROM gone \
         ON CONFLICT DO NOTHING) SELECT property_id FROM gone",
    )
    .bind(workspace_id)
    .bind(kept)
    .bind(removed)
    .fetch_all(&mut *conn)
    .await?;
    advance(conn, workspace_id, &moved, now).await?;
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

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ErasedProperties {
    pub ids: Vec<Uuid>,
    /// The files of what was erased, for the caller to delete after the commit.
    pub storage_keys: Vec<String>,
}

/// Takes the person out of every property, and empties the ones that nobody else owns, which are
/// the answer.
pub async fn erase_owner(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    now: OffsetDateTime,
) -> Result<ErasedProperties, UseCaseError> {
    lock_owned(conn, workspace_id, contact_id).await?;
    let left: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM properties.owners WHERE workspace_id = $1 AND contact_id = $2 \
         RETURNING property_id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let shared: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT property_id FROM properties.owners \
         WHERE workspace_id = $1 AND property_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&left)
    .fetch_all(&mut *conn)
    .await?;
    advance(conn, workspace_id, &shared, now).await?;

    let rows: Vec<PropertyRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {} FROM properties.properties p \
         WHERE p.workspace_id = $1 AND p.id = ANY ($2) AND p.id <> ALL ($3) ORDER BY p.id",
        columns()
    )))
    .bind(workspace_id)
    .bind(&left)
    .bind(&shared)
    .fetch_all(&mut *conn)
    .await?;
    let sql = format!(
        "UPDATE properties.properties SET version = $3, status = $4, anonymized_at = $5, \
         updated_at = $5, registry_number = NULL, registry_number_hash = NULL, ({}) = ROW ({}) \
         WHERE workspace_id = $1 AND id = $2",
        DATA_COLUMNS.join(", "),
        placeholders(6)
    );
    let mut erased = Vec::new();
    for row in rows {
        let before = StoredProperty::try_from(row)?.property;
        let property = before.anonymized(now);
        let record = property.record();
        let query = sqlx::query(AssertSqlSafe(sql.clone()))
            .bind(workspace_id)
            .bind(record.id)
            .bind(record.version)
            .bind(record.status.as_str())
            .bind(now);
        bind_data!(query, record.data).execute(&mut *conn).await?;
        let from = before.record().status;
        if from != Status::OffMarket {
            let statuses = Some([from, record.status]);
            insert_event(
                conn,
                HistoryKind::StatusChanged,
                statuses,
                &[],
                record,
                None,
            )
            .await?;
        }
        erased.push(record.id);
    }
    let mut storage_keys = erase_photos(conn, workspace_id, &erased).await?;
    storage_keys.extend(erase_documents(conn, workspace_id, &erased).await?);
    storage_keys.extend(erase_signer(conn, workspace_id, contact_id).await?);
    Ok(ErasedProperties {
        ids: erased,
        storage_keys,
    })
}

/// An authorization goes with the last person who gave it. Until then it is the proof of the
/// others, whoever owns the property now.
async fn erase_signer(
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

async fn erase_documents(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<Vec<String>, UseCaseError> {
    let keys = sqlx::query_scalar(
        "DELETE FROM properties.documents WHERE workspace_id = $1 AND property_id = ANY ($2) \
         RETURNING storage_key",
    );
    let keys = keys.bind(workspace_id).bind(property_ids);
    Ok(keys.fetch_all(conn).await?)
}

async fn erase_photos(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<Vec<String>, UseCaseError> {
    let rows: Vec<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
        "DELETE FROM properties.photos ph WHERE ph.workspace_id = $1 AND ph.property_id = ANY ($2) \
         RETURNING {}",
        photo_row::COLUMNS
    )))
    .bind(workspace_id)
    .bind(property_ids)
    .fetch_all(conn)
    .await?;
    let mut keys = Vec::new();
    for row in rows {
        keys.extend(Photo::try_from(row)?.keys());
    }
    Ok(keys)
}

#[cfg(test)]
mod tests;
