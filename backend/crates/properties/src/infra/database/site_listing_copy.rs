use shared_kernel::UseCaseError;
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use crate::enterprise::value_objects::PhotoOwner;

/// Of the columns of a property, what the site may show. A new column of it stays out until it is in one of these two
/// lists.
pub const PUBLIC: [&str; 25] = [
    "code_number",
    "category",
    "sale_price_cents",
    "accepts_financing",
    "accepts_exchange",
    "rent_cents",
    "guarantees",
    "available_from",
    "condominium_fee_cents",
    "property_tax_cents",
    "property_tax_period",
    "private_area",
    "total_area",
    "bedrooms",
    "suites",
    "bathrooms",
    "parking_spaces",
    "rooms",
    "floors",
    "built_in",
    "furnished",
    "private_bathroom",
    "state",
    "city",
    "district",
];

#[cfg(test)]
pub const PRIVATE: [&str; 33] = [
    "id",
    "workspace_id",
    "action_id",
    "registered_by_member_id",
    "purpose",
    "status",
    "title",
    "title_is_manual",
    "floor",
    "condominium_name",
    "zip_code",
    "street",
    "street_number",
    "complement",
    "block",
    "unit",
    "reference_points",
    "description",
    "private_notes",
    "search_text",
    "version",
    "created_at",
    "updated_at",
    "deleted_at",
    "removed_by_member_id",
    "registry_number",
    "registry_number_hash",
    "anonymized_at",
    "photos_version",
    "belongs_to",
    "captor_member_id",
    "leaving_since",
    "transferred_at",
];

pub fn public(table: &str) -> String {
    PUBLIC.map(|column| format!("{table}.{column}")).join(", ")
}

/// Called by who changes these columns, in the same transaction and with the property locked. Without a change that
/// the public sees, nothing is written. A place that was typed again is a text that nobody checked: the property leaves
/// the site until it is. A form that was open does not check it, neither of a property that has no row yet: `source_hash`.
pub async fn refresh(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    let is_new = "(l.state, l.city, l.district) IS DISTINCT FROM (p.state, p.city, p.district)";
    let sql = format!(
        "UPDATE properties.site_listings l SET ({}) = ROW ({}), changed_at = now(), \
         is_checked = l.is_checked AND NOT (l.is_chosen AND {is_new}), \
         version = l.version + CASE WHEN {is_new} THEN 1 ELSE 0 END \
         FROM properties.properties p \
         WHERE p.workspace_id = $1 AND p.id = $2 AND l.workspace_id = $1 AND l.property_id = $2 \
         AND ({}) IS DISTINCT FROM ({})",
        PUBLIC.join(", "),
        public("p"),
        public("l"),
        public("p"),
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(property_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// With its photos: nothing of a property that left stays for the site.
pub async fn erase(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM properties.site_listings WHERE property_id IN (SELECT property_id \
         FROM properties.site_listings WHERE workspace_id = $1 AND property_id = ANY ($2) \
         ORDER BY property_id FOR UPDATE)",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .execute(conn)
    .await?;
    Ok(())
}

/// The photos of the site, in the order that it shows them.
pub async fn photo_order(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    owner: PhotoOwner,
) -> Result<Vec<Uuid>, UseCaseError> {
    let PhotoOwner::Property(property_id) = owner else {
        return Ok(Vec::new());
    };
    let order = sqlx::query_scalar(
        "SELECT sp.photo_id FROM properties.site_listing_photos sp \
         JOIN properties.photos ph ON ph.id = sp.photo_id \
         WHERE sp.workspace_id = $1 AND sp.property_id = $2 ORDER BY ph.position",
    );
    let order = order.bind(workspace_id).bind(property_id);
    Ok(order.fetch_all(conn).await?)
}

pub async fn touch(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.site_listings SET changed_at = now() \
         WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(workspace_id)
    .bind(property_id)
    .execute(conn)
    .await?;
    Ok(())
}
