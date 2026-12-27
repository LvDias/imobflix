use shared_kernel::{Actor, UseCaseError};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::property_row::stored;
use super::seen_by::{bind_seen, seen as seen_by};
use crate::application::scope::{Access, Scope};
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
    pub is_leaving: bool,
    pub is_for_sale: bool,
    pub title: String,
    pub building_use: Option<BuildingUse>,
    pub category: &'static str,
    pub sale_price_cents: Option<i64>,
    /// `None` for who does not see the owners of this property.
    pub owner_ids: Option<Vec<Uuid>>,
    pub captor_member_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct DealCopyRow {
    version: i64,
    code_number: i32,
    is_removed: bool,
    is_anonymized: bool,
    is_leaving: bool,
    purpose: String,
    category: String,
    title: String,
    sale_price_cents: Option<i64>,
    shows_owners: bool,
    owner_ids: Vec<Uuid>,
    captor_member_id: Option<Uuid>,
}

/// Removed ones too, but not one that left with its broker. `None` also for who does not see even the overview. The
/// caller has checked that the account has properties and that the reader may see them.
pub async fn deal_copy(
    pool: &PgPool,
    actor: &Actor,
    id: Uuid,
) -> Result<Option<DealCopy>, UseCaseError> {
    let scope = Scope::from(actor);
    let (seen, whole) = (scope.seen(Access::Overview), scope.seen(Access::Everything));
    let row = format!(
        "SELECT version, code_number, captor_member_id, deleted_at IS NOT NULL AS is_removed, \
         anonymized_at IS NOT NULL AS is_anonymized, leaving_since IS NOT NULL AS is_leaving, \
         purpose, category, title, \
         sale_price_cents, coalesce({}, FALSE) AS shows_owners, ARRAY(SELECT contact_id FROM properties.owners \
         WHERE workspace_id = $1 AND property_id = $2) AS owner_ids \
         FROM properties.properties p WHERE workspace_id = $1 AND id = $2 AND transferred_at IS NULL AND {}",
        seen_by("p", 5),
        seen_by("p", 3)
    );
    let row = sqlx::query_as(AssertSqlSafe(row))
        .bind(seen.workspace_id)
        .bind(id);
    let row = bind_seen!(bind_seen!(row, seen), whole);
    let row: Option<DealCopyRow> = row.fetch_optional(pool).await?;
    row.map(|row| {
        let category = stored("properties.category", Category::parse(&row.category))?;
        let purpose = stored("properties.purpose", Purpose::parse(&row.purpose))?;
        Ok(DealCopy {
            id,
            version: row.version,
            code: property_code(row.code_number),
            is_removed: row.is_removed,
            is_anonymized: row.is_anonymized,
            is_leaving: row.is_leaving,
            is_for_sale: purpose.has_sale(),
            title: row.title,
            building_use: category.building_use(),
            category: category.label(),
            sale_price_cents: row.sale_price_cents,
            owner_ids: row.shows_owners.then_some(row.owner_ids),
            captor_member_id: row.captor_member_id,
        })
    })
    .transpose()
}

/// The code, the title and whether it was removed, of the ones that `actor` sees whole now.
pub async fn named_properties(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, String, String, bool)>, UseCaseError> {
    named(pool, actor, ids, Access::Everything).await
}

/// The same, also of the ones that `actor` sees only in the overview, as `deal_copy` finds them.
pub async fn overviewed_properties(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, String, String, bool)>, UseCaseError> {
    named(pool, actor, ids, Access::Overview).await
}

async fn named(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
    access: Access,
) -> Result<Vec<(Uuid, String, String, bool)>, UseCaseError> {
    let seen = Scope::from(actor).seen(access);
    let sql = format!(
        "SELECT id, code_number, title, deleted_at IS NOT NULL FROM properties.properties p \
         WHERE workspace_id = $1 AND id = ANY ($2) AND {}",
        seen_by("p", 3)
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql))
        .bind(seen.workspace_id)
        .bind(ids);
    let rows: Vec<(Uuid, i32, String, bool)> = bind_seen!(rows, seen).fetch_all(pool).await?;
    let named = rows
        .into_iter()
        .map(|(id, number, title, is_removed)| (id, property_code(number), title, is_removed));
    Ok(named.collect())
}

/// Until the transaction ends, the property stays as it was in this version, and does not start to leave with its
/// broker. Contacts and deals are locked before.
pub async fn hold_property(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    version: i64,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL \
         AND leaving_since IS NULL FOR SHARE",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(version)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(|| UseCaseError::Conflict("property".into()))
}

/// None once the property left with its broker.
pub async fn property_owners(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT o.contact_id FROM properties.owners o JOIN properties.properties p \
         ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.workspace_id = $1 AND o.property_id = $2 AND p.transferred_at IS NULL \
         ORDER BY o.contact_id",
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

/// What a deal copies from a development, and nothing else: no address and no notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevelopmentCopy {
    pub id: Uuid,
    pub version: i64,
    pub catalog_version: i64,
    pub is_removed: bool,
    pub name: String,
    pub developer_name: String,
    pub building_use: Option<BuildingUse>,
    pub category: &'static str,
    pub floor_plan: Option<FloorPlanCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorPlanCopy {
    pub id: Uuid,
    pub version: i64,
    pub is_removed: bool,
    pub name: String,
    pub building_use: Option<BuildingUse>,
    pub category: &'static str,
    pub price: Option<ListedPrice>,
}

/// In the last price list that started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedPrice {
    pub price_cents: i64,
    pub is_in_force: bool,
    pub ends_on: Option<Date>,
}

#[derive(sqlx::FromRow)]
struct DevelopmentCopyRow {
    version: i64,
    catalog_version: i64,
    is_removed: bool,
    name: String,
    developer_name: String,
    category: String,
    plan_id: Option<Uuid>,
    plan_version: Option<i64>,
    plan_is_removed: bool,
    plan_name: Option<String>,
    plan_category: Option<String>,
    price_cents: Option<i64>,
    ends_on: Option<Date>,
}

/// A removed one too, and its floor plan only when it is of this development. The caller has checked that the
/// account has developments and that the reader may see them.
pub async fn development_copy(
    pool: &PgPool,
    workspace_id: Uuid,
    id: Uuid,
    floor_plan_id: Option<Uuid>,
    today: Date,
) -> Result<Option<DevelopmentCopy>, UseCaseError> {
    let row: Option<DevelopmentCopyRow> = sqlx::query_as(
        "SELECT d.version, d.catalog_version, d.deleted_at IS NOT NULL AS is_removed, d.name, \
         v.name AS developer_name, d.category, f.id AS plan_id, f.version AS plan_version, \
         f.deleted_at IS NOT NULL AS plan_is_removed, f.name AS plan_name, \
         f.category AS plan_category, last.price_cents, last.ends_on \
         FROM properties.developments d \
         JOIN properties.developers v ON v.workspace_id = d.workspace_id AND v.id = d.developer_id \
         LEFT JOIN properties.floor_plans f ON f.workspace_id = d.workspace_id \
         AND f.development_id = d.id AND f.id = $3 \
         LEFT JOIN LATERAL (SELECT r.price_cents, l.ends_on FROM properties.price_lists l \
         LEFT JOIN properties.price_list_prices r ON r.workspace_id = l.workspace_id \
         AND r.price_list_id = l.id AND r.floor_plan_id = f.id \
         WHERE l.workspace_id = d.workspace_id AND l.development_id = d.id AND l.starts_on <= $4 \
         ORDER BY l.starts_on DESC LIMIT 1) last ON true \
         WHERE d.workspace_id = $1 AND d.id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(floor_plan_id)
    .bind(today)
    .fetch_optional(pool)
    .await?;
    row.map(|row| {
        let category = stored("developments.category", Category::parse(&row.category))?;
        let plan = row.plan_id.zip(row.plan_version);
        let plan = plan.zip(row.plan_name.zip(row.plan_category));
        let floor_plan = plan
            .map(|((id, version), (name, category))| {
                let category = stored("floor_plans.category", Category::parse(&category))?;
                Ok::<_, UseCaseError>(FloorPlanCopy {
                    id,
                    version,
                    is_removed: row.plan_is_removed,
                    name,
                    building_use: category.building_use(),
                    category: category.label(),
                    price: row.price_cents.map(|price_cents| ListedPrice {
                        price_cents,
                        is_in_force: row.ends_on.is_none_or(|ends_on| ends_on >= today),
                        ends_on: row.ends_on,
                    }),
                })
            })
            .transpose()?;
        Ok(DevelopmentCopy {
            id,
            version: row.version,
            catalog_version: row.catalog_version,
            is_removed: row.is_removed,
            name: row.name,
            developer_name: row.developer_name,
            building_use: category.building_use(),
            category: category.label(),
            floor_plan,
        })
    })
    .transpose()
}

/// Until the transaction ends, the development, its price lists and this floor plan stay as they were in these
/// versions: every write of any of them locks the development. Contacts and deals are locked before.
pub async fn hold_development(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    (id, version, catalog_version): (Uuid, i64, i64),
    floor_plan: Option<(Uuid, i64)>,
) -> Result<(), UseCaseError> {
    let changed = || UseCaseError::Conflict("development".into());
    sqlx::query(
        "SELECT 1 FROM properties.developments WHERE workspace_id = $1 AND id = $2 \
         AND version = $3 AND catalog_version = $4 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(version)
    .bind(catalog_version)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(changed)?;
    let Some((floor_plan_id, version)) = floor_plan else {
        return Ok(());
    };
    // In a second statement, to see what was committed while the first one waited.
    sqlx::query(
        "SELECT 1 FROM properties.floor_plans WHERE workspace_id = $1 AND development_id = $2 \
         AND id = $3 AND version = $4 AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(floor_plan_id)
    .bind(version)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(changed)
}

/// Each one and whether it was removed, without the ones of a removed development.
pub async fn linked_floor_plans(
    pool: &PgPool,
    workspace_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT f.id, f.deleted_at IS NOT NULL FROM properties.floor_plans f \
         JOIN properties.developments d ON d.workspace_id = f.workspace_id AND d.id = f.development_id \
         WHERE f.workspace_id = $1 AND f.id = ANY ($2) AND d.deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(ids)
    .fetch_all(pool)
    .await?)
}

/// Of each development, also of a removed one.
pub async fn developer_names(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    development_ids: &[Uuid],
) -> Result<Vec<(Uuid, String)>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT d.id, v.name FROM properties.developments d \
         JOIN properties.developers v ON v.workspace_id = d.workspace_id AND v.id = d.developer_id \
         WHERE d.workspace_id = $1 AND d.id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(development_ids)
    .fetch_all(conn)
    .await?)
}
