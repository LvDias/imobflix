use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::stored;
use crate::application::repositories::traits::StoredPropertySearch;
use crate::enterprise::entities::PropertySearch;
use crate::enterprise::value_objects::{SearchPurpose, SearchedCategory};

pub const COLUMNS: &str = "s.purpose, s.state, s.city, s.districts, s.categories, s.bedrooms_from, s.price_from_cents, s.price_to_cents";

/// Also how it waits in the package of a broker who left.
#[derive(Serialize, Deserialize, sqlx::FromRow)]
pub struct SearchColumns {
    purpose: Option<String>,
    state: Option<String>,
    city: Option<String>,
    districts: Vec<String>,
    categories: Vec<String>,
    bedrooms_from: Option<i16>,
    price_from_cents: Option<i64>,
    price_to_cents: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct StoredRow {
    contact_id: Uuid,
    version: i64,
    #[sqlx(flatten)]
    columns: SearchColumns,
}

impl TryFrom<SearchColumns> for PropertySearch {
    type Error = UseCaseError;

    fn try_from(row: SearchColumns) -> Result<Self, Self::Error> {
        let purpose = row
            .purpose
            .map(|purpose| stored("property_searches.purpose", SearchPurpose::parse(&purpose)));
        let categories = row.categories.iter().map(|category| {
            stored(
                "property_searches.categories",
                SearchedCategory::parse(category),
            )
        });
        Ok(Self {
            purpose: purpose.transpose()?,
            state: row.state,
            city: row.city,
            districts: row.districts,
            categories: categories.collect::<Result<_, _>>()?,
            bedrooms_from: row.bedrooms_from,
            price_from_cents: row.price_from_cents,
            price_to_cents: row.price_to_cents,
        })
    }
}

/// Of a customer that the caller already found.
pub async fn find(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    is_to_change: bool,
) -> Result<Option<StoredPropertySearch>, UseCaseError> {
    let lock = if is_to_change { "FOR UPDATE" } else { "" };
    let row: Option<StoredRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT s.contact_id, s.version, {COLUMNS} FROM customers.property_searches s \
         WHERE s.workspace_id = $1 AND s.contact_id = $2 {lock}"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_optional(conn)
    .await?;
    row.map(|row| {
        Ok(StoredPropertySearch {
            search: row.columns.try_into()?,
            version: row.version,
        })
    })
    .transpose()
}

/// False when the customer already has one, which may be from after the caller looked.
pub async fn insert(
    conn: &mut PgConnection,
    (workspace_id, contact_id): (Uuid, Uuid),
    search: &PropertySearch,
    author_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let categories: Vec<&str> = search.categories.iter().map(|one| one.as_str()).collect();
    let inserted = sqlx::query(
        "INSERT INTO customers.property_searches (workspace_id, contact_id, purpose, state, city, districts, \
         categories, bedrooms_from, price_from_cents, price_to_cents, recorded_by_user_id, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         ON CONFLICT (workspace_id, contact_id) DO NOTHING",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(search.purpose.map(SearchPurpose::as_str))
    .bind(&search.state)
    .bind(&search.city)
    .bind(&search.districts)
    .bind(categories)
    .bind(search.bedrooms_from)
    .bind(search.price_from_cents)
    .bind(search.price_to_cents)
    .bind(author_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

/// The caller holds both customers. The kept one stays with its own, and takes the one of the other only when that one
/// is more filled: comprar or alugar alone matches nothing, and never deletes a complete one. The version passes both, so
/// that no screen open on either saves over it.
pub async fn merge(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    author_id: Uuid,
    kept: Uuid,
    removed: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let rows: Vec<StoredRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT s.contact_id, s.version, {COLUMNS} FROM customers.property_searches s \
         WHERE s.workspace_id = $1 AND s.contact_id IN ($2, $3) ORDER BY s.contact_id FOR UPDATE"
    )))
    .bind(workspace_id)
    .bind(kept)
    .bind(removed)
    .fetch_all(&mut *conn)
    .await?;
    let (mut of_kept, mut of_removed) = (None, None);
    for row in rows {
        let search: PropertySearch = row.columns.try_into()?;
        let filled = (search.is_filled(), search != PropertySearch::default());
        let side = if row.contact_id == kept {
            &mut of_kept
        } else {
            &mut of_removed
        };
        *side = Some((row.version, filled));
    }
    let Some((removed_version, removed_filled)) = of_removed else {
        return Ok(());
    };
    let (kept_version, kept_filled) = of_kept.unwrap_or_default();
    let stays = kept_filled >= removed_filled;
    let lost = if stays { removed } else { kept };
    sqlx::query(
        "DELETE FROM customers.property_searches WHERE workspace_id = $1 AND contact_id = $2",
    )
    .bind(workspace_id)
    .bind(lost)
    .execute(&mut *conn)
    .await?;
    if stays {
        return Ok(());
    }
    sqlx::query(
        "UPDATE customers.property_searches SET contact_id = $3, version = $4, updated_at = $5, \
         has_other_author = has_other_author OR recorded_by_user_id <> $6 \
         WHERE workspace_id = $1 AND contact_id = $2",
    )
    .bind(workspace_id)
    .bind(removed)
    .bind(kept)
    .bind(removed_version + kept_version + 1)
    .bind(now)
    .bind(author_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// With the ones of who was merged into the person, if any was left.
pub async fn erase(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM customers.property_searches WHERE workspace_id = $1 AND contact_id IN \
         (SELECT id FROM customers.contacts WHERE workspace_id = $1 AND (id = $2 OR merged_into_id = $2))",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// What goes with the broker: only one that nobody else wrote in.
pub async fn written_only_by(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    broker: Uuid,
) -> Result<Option<SearchColumns>, UseCaseError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM customers.property_searches s WHERE s.workspace_id = $1 AND s.contact_id = $2 \
         AND s.recorded_by_user_id = $3 AND NOT s.has_other_author"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .bind(broker)
    .fetch_optional(conn)
    .await?)
}
