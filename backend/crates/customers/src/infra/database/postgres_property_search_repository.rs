use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::membership;
use super::property_searches::{COLUMNS, SearchColumns, find, insert};
use super::scope::sees_contact;
use crate::application::ports::PropertyOffer;
use crate::application::repositories::traits::{
    PropertySearchAudit, PropertySearchRepository, SearchingContact, StoredPropertySearch,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::PropertySearch;
use crate::enterprise::value_objects::SearchPurpose;

pub struct PostgresPropertySearchRepository {
    pool: PgPool,
}

impl PostgresPropertySearchRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Held, an erasure, a merge or a removal waits.
async fn require_contact(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    is_held: bool,
) -> Result<(), UseCaseError> {
    let sees = sees_contact("c", 3);
    let lock = if is_held { "FOR SHARE" } else { "" };
    let found: Option<Uuid> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT c.id FROM customers.contacts c \
         WHERE c.workspace_id = $1 AND c.id = $2 AND c.deleted_at IS NULL AND {sees} {lock}"
    )))
    .bind(scope.workspace_id())
    .bind(contact_id)
    .bind(scope.only_member())
    .fetch_optional(conn)
    .await?;
    found.map(drop).ok_or(UseCaseError::NotFound("contact"))
}

fn changed_meanwhile() -> UseCaseError {
    UseCaseError::Conflict("property_search".into())
}

#[derive(sqlx::FromRow)]
struct SearchingRow {
    contact_id: Uuid,
    name: String,
    #[sqlx(flatten)]
    columns: SearchColumns,
}

/// The searches `s` of the customers `c` that the member $2 sees, and that the property satisfies in every field that
/// is filled. `properties::wanted_properties` has the other direction of the same rule, and a test compares the two.
fn searching() -> String {
    let sees = sees_contact("c", 2);
    let price = "CASE s.purpose WHEN 'sale' THEN $10::bigint WHEN 'rent' THEN $11::bigint END";
    format!(
        "FROM customers.property_searches s JOIN customers.contacts c \
         ON c.workspace_id = s.workspace_id AND c.id = s.contact_id \
         WHERE s.workspace_id = $1 AND s.is_filled AND c.deleted_at IS NULL AND {sees} \
         AND (s.purpose IS NULL OR CASE s.purpose WHEN 'sale' THEN $3::boolean ELSE $4::boolean END) \
         AND (s.city_key IS NULL OR s.city_key = (SELECT customers.search_key($5::text))) \
         AND (s.state IS NULL OR s.state = $6::text) \
         AND (cardinality(s.districts) = 0 OR (SELECT customers.search_key($7::text)) = ANY (s.district_keys)) \
         AND (cardinality(s.categories) = 0 OR $8::text = ANY (s.categories)) \
         AND (s.bedrooms_from IS NULL OR s.bedrooms_from <= $9::smallint) \
         AND (s.price_from_cents IS NULL OR {price} >= s.price_from_cents) \
         AND (s.price_to_cents IS NULL OR {price} <= s.price_to_cents)"
    )
}

macro_rules! bind_offer {
    ($query:expr, $scope:expr, $offer:expr) => {
        $query
            .bind($scope.workspace_id())
            .bind($scope.only_member())
            .bind($offer.is_for_sale)
            .bind($offer.is_for_rent)
            .bind(&$offer.city)
            .bind(&$offer.state)
            .bind(&$offer.district)
            .bind($offer.category.as_str())
            .bind($offer.bedrooms)
            .bind($offer.sale_price_cents)
            .bind($offer.rent_cents)
    };
}

#[async_trait]
impl PropertySearchRepository for PostgresPropertySearchRepository {
    async fn find(
        &self,
        scope: Scope,
        contact_id: Uuid,
    ) -> Result<Option<StoredPropertySearch>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        require_contact(&mut conn, scope, contact_id, false).await?;
        find(&mut conn, scope.workspace_id(), contact_id, false).await
    }

    async fn save(
        &self,
        scope: Scope,
        author_id: Uuid,
        contact_id: Uuid,
        search: PropertySearch,
        version: Option<i64>,
        audit: PropertySearchAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        require_contact(&mut tx, scope, contact_id, true).await?;
        let current = find(&mut tx, workspace_id, contact_id, true).await?;
        let current_version = current.as_ref().map(|current| current.version);
        let before = current.map(|current| current.search).unwrap_or_default();
        let fields = before.changed_fields(&search);
        if fields.is_empty() {
            return Ok(());
        }
        if current_version != version {
            return Err(changed_meanwhile());
        }
        let now = clock::now();
        if current_version.is_none() {
            // Somebody else may have written one since the reading above, which had no row to lock.
            if !insert(&mut tx, (workspace_id, contact_id), &search, author_id, now).await? {
                return Err(changed_meanwhile());
            }
        } else {
            let categories: Vec<&str> = search.categories.iter().map(|one| one.as_str()).collect();
            sqlx::query(
                "UPDATE customers.property_searches SET purpose = $3, state = $4, city = $5, districts = $6, \
                 categories = $7, bedrooms_from = $8, price_from_cents = $9, price_to_cents = $10, \
                 version = version + 1, updated_at = $11, \
                 has_other_author = has_other_author OR recorded_by_user_id <> $12 \
                 WHERE workspace_id = $1 AND contact_id = $2",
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
            .bind(now)
            .bind(author_id)
            .execute(&mut *tx)
            .await?;
        }
        outbox::publish(&mut tx, &audit(&fields)?).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_searching(
        &self,
        scope: Scope,
        offer: &PropertyOffer,
        page: PageRequest,
    ) -> Result<(Vec<SearchingContact>, u64), UseCaseError> {
        let searching = searching();
        let total = format!("SELECT count(*) {searching}");
        let total: i64 = bind_offer!(sqlx::query_scalar(AssertSqlSafe(total)), scope, offer)
            .fetch_one(&self.pool)
            .await?;
        let list = format!(
            "SELECT c.id AS contact_id, c.name, {COLUMNS} {searching} \
             ORDER BY s.updated_at DESC, s.contact_id LIMIT $12 OFFSET $13"
        );
        let rows: Vec<SearchingRow> =
            bind_offer!(sqlx::query_as(AssertSqlSafe(list)), scope, offer)
                .bind(page.limit())
                .bind(page.offset())
                .fetch_all(&self.pool)
                .await?;
        let contacts = rows.into_iter().map(|row| {
            Ok(SearchingContact {
                contact_id: row.contact_id,
                name: row.name,
                search: row.columns.try_into()?,
            })
        });
        let contacts = contacts.collect::<Result<_, UseCaseError>>()?;
        Ok((contacts, total.unsigned_abs()))
    }
}

// After the macro that it uses.
#[cfg(test)]
mod tests;
