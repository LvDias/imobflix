use shared_kernel::{Actor, PageRequest, UseCaseError};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::property_row::stored;
use super::seen_by::{bind_seen, seen as seen_by};
use crate::application::scope::{Access, Scope};
use crate::enterprise::entities::property_code;
use crate::enterprise::value_objects::{Category, Purpose};

/// What a search of a customer is compared with: only what the overview shows, never the owner or the exact address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyOffer {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_available: bool,
    pub is_for_sale: bool,
    pub is_for_rent: bool,
    pub category: Category,
    pub state: String,
    pub city: String,
    pub district: String,
    pub bedrooms: Option<i16>,
    pub sale_price_cents: Option<i64>,
    pub rent_cents: Option<i64>,
}

/// Each empty field accepts every property. The prices are the ones of `purpose`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WantedProperty {
    pub purpose: Option<Purpose>,
    pub state: Option<String>,
    pub city: Option<String>,
    pub districts: Vec<String>,
    pub categories: Vec<Category>,
    pub bedrooms_from: Option<i16>,
    pub price_from_cents: Option<i64>,
    pub price_to_cents: Option<i64>,
}

const AVAILABLE: &str =
    "(p.status = 'available' AND p.anonymized_at IS NULL AND p.leaving_since IS NULL)";

#[derive(sqlx::FromRow)]
struct OfferRow {
    id: Uuid,
    code_number: i32,
    title: String,
    is_available: bool,
    purpose: String,
    category: String,
    state: String,
    city: String,
    district: String,
    bedrooms: Option<i16>,
    sale_price_cents: Option<i64>,
    rent_cents: Option<i64>,
}

fn columns() -> String {
    format!(
        "p.id, p.code_number, p.title, {AVAILABLE} AS is_available, p.purpose, p.category, p.state, p.city, \
         p.district, p.bedrooms, p.sale_price_cents, p.rent_cents"
    )
}

impl TryFrom<OfferRow> for PropertyOffer {
    type Error = UseCaseError;

    fn try_from(row: OfferRow) -> Result<Self, Self::Error> {
        let purpose = stored("properties.purpose", Purpose::parse(&row.purpose))?;
        Ok(Self {
            id: row.id,
            code: property_code(row.code_number),
            title: row.title,
            is_available: row.is_available,
            is_for_sale: purpose.has_sale(),
            is_for_rent: purpose.has_rent(),
            category: stored("properties.category", Category::parse(&row.category))?,
            state: row.state,
            city: row.city,
            district: row.district,
            bedrooms: row.bedrooms,
            sale_price_cents: row.sale_price_cents,
            rent_cents: row.rent_cents,
        })
    }
}

/// `None` for one that was removed or that `actor` does not see even in the overview. The caller has checked that the
/// account has properties and that the reader may see them.
pub async fn property_offer(
    pool: &PgPool,
    actor: &Actor,
    id: Uuid,
) -> Result<Option<PropertyOffer>, UseCaseError> {
    let seen = Scope::from(actor).seen(Access::Overview);
    let sql = format!(
        "SELECT {} FROM properties.properties p \
         WHERE p.workspace_id = $1 AND p.id = $2 AND p.deleted_at IS NULL AND {}",
        columns(),
        seen_by("p", 3)
    );
    let row = sqlx::query_as(AssertSqlSafe(sql))
        .bind(seen.workspace_id)
        .bind(id);
    let row: Option<OfferRow> = bind_seen!(row, seen).fetch_optional(pool).await?;
    row.map(TryInto::try_into).transpose()
}

/// The parameters are the ones of `bind_wanted`, up to `$11`. No index has the city: the account finds the rows.
fn found() -> String {
    let price = "CASE $2 WHEN 'sale' THEN p.sale_price_cents WHEN 'rent' THEN p.rent_cents END";
    format!(
        "FROM properties.properties p WHERE p.workspace_id = $1 AND p.deleted_at IS NULL AND {AVAILABLE} \
         AND ($2::text IS NULL OR p.purpose IN ($2, 'sale_and_rent')) \
         AND ($3::text IS NULL OR p.state = $3) \
         AND ($4::text IS NULL OR properties.search_key(p.city) = (SELECT properties.search_key($4))) \
         AND (cardinality($5::text[]) = 0 OR properties.search_key(p.district) \
              = ANY (ARRAY(SELECT properties.search_key(district) FROM unnest($5::text[]) district))) \
         AND (cardinality($6::text[]) = 0 OR p.category = ANY ($6)) \
         AND ($7::smallint IS NULL OR p.bedrooms >= $7) \
         AND ($8::bigint IS NULL OR {price} >= $8) \
         AND ($9::bigint IS NULL OR {price} <= $9) AND {}",
        seen_by("p", 10)
    )
}

macro_rules! bind_wanted {
    ($query:expr, $seen:expr, $wanted:expr) => {{
        let categories: Vec<&str> = $wanted.categories.iter().map(|one| one.as_str()).collect();
        bind_seen!(
            $query
                .bind($seen.workspace_id)
                .bind($wanted.purpose.map(Purpose::as_str))
                .bind(&$wanted.state)
                .bind(&$wanted.city)
                .bind(&$wanted.districts)
                .bind(categories)
                .bind($wanted.bedrooms_from)
                .bind($wanted.price_from_cents)
                .bind($wanted.price_to_cents),
            $seen
        )
    }};
}

/// The available ones that `actor` sees at least in the overview, the last changed first, and how many they are. What a
/// property does not say never satisfies what was asked for.
pub async fn wanted_properties(
    pool: &PgPool,
    actor: &Actor,
    wanted: &WantedProperty,
    page: PageRequest,
) -> Result<(Vec<PropertyOffer>, u64), UseCaseError> {
    let seen = Scope::from(actor).seen(Access::Overview);
    let found = found();
    let total = format!("SELECT count(*) {found}");
    let total: i64 = bind_wanted!(sqlx::query_scalar(AssertSqlSafe(total)), seen, wanted)
        .fetch_one(pool)
        .await?;
    let sql = format!(
        "SELECT {} {found} ORDER BY p.updated_at DESC, p.id LIMIT $12 OFFSET $13",
        columns()
    );
    let rows: Vec<OfferRow> = bind_wanted!(sqlx::query_as(AssertSqlSafe(sql)), seen, wanted)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(pool)
        .await?;
    let offers = rows.into_iter().map(TryInto::try_into);
    Ok((offers.collect::<Result<_, _>>()?, total.unsigned_abs()))
}

#[cfg(test)]
mod tests;
