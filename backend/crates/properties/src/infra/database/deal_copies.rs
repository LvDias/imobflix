use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::property_row::stored;
use crate::enterprise::entities::property_code;
use crate::enterprise::value_objects::{BuildingUse, Category, Purpose};

/// What a deal copies from a property, and nothing else: no address and no notes. The
/// owners, only by id, to say whether one is in the deal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealCopy {
    pub id: Uuid,
    pub version: i64,
    pub code: String,
    pub is_removed: bool,
    pub is_anonymized: bool,
    pub is_for_sale: bool,
    pub title: String,
    pub building_use: Option<BuildingUse>,
    pub category: &'static str,
    pub sale_price_cents: Option<i64>,
    pub owner_ids: Vec<Uuid>,
}

#[derive(sqlx::FromRow)]
struct DealCopyRow {
    version: i64,
    code_number: i32,
    is_removed: bool,
    is_anonymized: bool,
    purpose: String,
    category: String,
    title: String,
    sale_price_cents: Option<i64>,
    owner_ids: Vec<Uuid>,
}

/// Removed ones too. The caller has checked that the account has properties and that the reader may see them.
pub async fn deal_copy(
    pool: &PgPool,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<DealCopy>, UseCaseError> {
    let row: Option<DealCopyRow> = sqlx::query_as(
        "SELECT version, code_number, deleted_at IS NOT NULL AS is_removed, \
         anonymized_at IS NOT NULL AS is_anonymized, purpose, category, title, \
         sale_price_cents, ARRAY(SELECT contact_id FROM properties.owners \
         WHERE workspace_id = $1 AND property_id = $2) AS owner_ids \
         FROM properties.properties WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_optional(pool)
    .await?;
    row.map(|row| {
        let category = stored("properties.category", Category::parse(&row.category))?;
        let purpose = stored("properties.purpose", Purpose::parse(&row.purpose))?;
        Ok(DealCopy {
            id,
            version: row.version,
            code: property_code(row.code_number),
            is_removed: row.is_removed,
            is_anonymized: row.is_anonymized,
            is_for_sale: purpose.has_sale(),
            title: row.title,
            building_use: category.building_use(),
            category: category.label(),
            sale_price_cents: row.sale_price_cents,
            owner_ids: row.owner_ids,
        })
    })
    .transpose()
}

/// Until the transaction ends, the property stays as it was in this version. Contacts and deals are locked before.
pub async fn hold_property(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    version: i64,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(version)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(|| UseCaseError::Conflict("property".into()))
}

pub async fn property_owners(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT contact_id FROM properties.owners \
         WHERE workspace_id = $1 AND property_id = $2 ORDER BY contact_id",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_all(conn)
    .await?)
}

/// Every write of the owners locks the property, so they stay the same until the transaction ends.
/// Contacts and deals are locked before.
pub async fn hold_property_owners(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.properties WHERE workspace_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(workspace_id)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    property_owners(conn, workspace_id, id).await
}
