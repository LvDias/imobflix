use serde_json::json;
use shared_kernel::{OutboxEvent, PROPERTY_OFFER_CLOSED, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::catalogue_epoch::{Cause, raise_offers};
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
/// the public sees, nothing is written. A place that was typed again is a text that nobody checked, on the site or not:
/// the property leaves the site until it is. A form that was open does not check it, neither of a property that has no
/// row yet: `source_hash`.
pub async fn refresh(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    let is_new = "(l.state, l.city, l.district) IS DISTINCT FROM (p.state, p.city, p.district)";
    let sql = format!(
        "UPDATE properties.site_listings l SET ({}) = ROW ({}), changed_at = now(), \
         is_checked = l.is_checked AND NOT {is_new}, \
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

/// With its photos, and its offer in the catalogue: nothing of a property that left stays for who is outside.
pub async fn erase(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.site_listings WHERE workspace_id = $1 AND property_id = ANY ($2) \
         ORDER BY property_id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .execute(&mut *conn)
    .await?;
    close_offers(conn, workspace_id, property_ids).await?;
    sqlx::query(
        "DELETE FROM properties.site_listings WHERE workspace_id = $1 AND property_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .execute(conn)
    .await?;
    Ok(())
}

/// The property was removed, and it may be restored. An offer that our team holds stays, out of everywhere, or restoring
/// and offering it again would end the hold (criterion 34). Its copy waits to be checked, so it never comes back alone.
pub async fn remove(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    let offer: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT o.id, o.held_at IS NOT NULL FROM properties.site_listings l \
         JOIN properties.catalogue_offers o ON o.workspace_id = l.workspace_id AND o.property_id = l.property_id \
         WHERE l.workspace_id = $1 AND l.property_id = $2 FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((offer_id, true)) = offer else {
        return erase(conn, workspace_id, &[property_id]).await;
    };
    sqlx::query(
        "UPDATE properties.site_listings SET is_chosen = false, is_checked = false, highlight_position = NULL, \
         version = version + 1 WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(workspace_id)
    .bind(property_id)
    .execute(&mut *conn)
    .await?;
    // By the numbers, and not by the event of an offer that closed: that one, late, would end what was asked after it is
    // shown again with the same id.
    raise_offers(conn, workspace_id, &[offer_id], None, Cause::OfferClosed).await
}

/// The properties and their copies are already locked. The event ends what was asked and released by these offers.
pub async fn close_offers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let closed: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM properties.catalogue_offers WHERE workspace_id = $1 AND property_id = ANY ($2) \
         RETURNING id",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .fetch_all(&mut *conn)
    .await?;
    let events: Vec<OutboxEvent> = closed
        .into_iter()
        .map(|offer_id| {
            let payload = json!({ "offer_id": offer_id });
            OutboxEvent::new(workspace_id, PROPERTY_OFFER_CLOSED, payload)
        })
        .collect();
    outbox::publish_all(conn, &events).await
}

pub async fn is_offered(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<bool, UseCaseError> {
    let is_offered = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.catalogue_offers \
         WHERE workspace_id = $1 AND property_id = $2)",
    );
    let is_offered = is_offered.bind(workspace_id).bind(property_id);
    Ok(is_offered.fetch_one(conn).await?)
}

/// A key in the catalogue for each photo of the copy that has none there. The ones that left the copy left with it.
pub async fn name_offer_photos(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO properties.catalogue_offer_photos (catalogue_key, workspace_id, offer_id, property_id, photo_id) \
         SELECT gen_random_uuid(), o.workspace_id, o.id, o.property_id, sp.photo_id FROM properties.catalogue_offers o \
         JOIN properties.site_listing_photos sp ON sp.workspace_id = o.workspace_id AND sp.property_id = o.property_id \
         WHERE o.workspace_id = $1 AND o.property_id = $2 ON CONFLICT (offer_id, photo_id) DO NOTHING",
    )
    .bind(workspace_id)
    .bind(property_id)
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
