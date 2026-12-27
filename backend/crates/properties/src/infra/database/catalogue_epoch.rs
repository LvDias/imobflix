//! The number of a reader in an offer (criterion 29 of `docs/product/catalogue.md`). A request with an old one never
//! opens the address, so it goes up in the transaction of what changed, with the property already locked, whether the
//! catalogue is on or not.

use serde_json::json;
use shared_kernel::{OutboxEvent, PROPERTY_OFFER_ACCESS_ENDED, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::postgres_property_repository::current_authorization;
use crate::enterprise::entities::Property;

/// Why the number of a reader went up the last time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    AuthorizationOrOwner,
    Address,
    Audience,
    /// Removed while our team holds it: the offer keeps its id, and may be shown again.
    OfferClosed,
}

impl Cause {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AuthorizationOrOwner => "authorization_or_owner",
            Self::Address => "address",
            Self::Audience => "audience",
            Self::OfferClosed => "offer_closed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::AuthorizationOrOwner,
            Self::Address,
            Self::Audience,
            Self::OfferClosed,
        ]
        .into_iter()
        .find(|cause| cause.as_str() == value)
    }
}

/// For every reader of the offers of these properties.
pub async fn raise(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
    cause: Cause,
) -> Result<(), UseCaseError> {
    let offers = lock_offers(conn, workspace_id, property_ids).await?;
    raise_offers(conn, workspace_id, &offers, None, cause).await
}

/// After the data of a property was written. Every part of the address that a release shows counts.
pub async fn raise_moved(
    conn: &mut PgConnection,
    before: &Property,
    after: &Property,
) -> Result<(), UseCaseError> {
    if address(before) == address(after) {
        return Ok(());
    }
    let record = after.record();
    raise(conn, record.workspace_id, &[record.id], Cause::Address).await
}

fn address(property: &Property) -> ([&str; 3], [Option<&str>; 7], Option<i16>) {
    let data = property.data();
    let place = [&data.state, &data.city, &data.district].map(String::as_str);
    let rest = [
        &data.condominium_name,
        &data.zip_code,
        &data.street,
        &data.number,
        &data.complement,
        &data.block,
        &data.unit,
    ];
    (place, rest.map(Option::as_deref), data.floor)
}

/// Beside a write of an authorization: for every reader of the offers whose authorization for sale, or its signed file,
/// is not the one that the captor confirmed. The version of the copy goes up too, so a form that was open does not
/// confirm an authorization that it did not show.
pub async fn raise_replaced(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let offers = lock_offers(conn, workspace_id, property_ids).await?;
    if offers.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "UPDATE properties.site_listings l SET version = l.version + 1 \
         FROM properties.catalogue_offers o \
         JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         CROSS JOIN LATERAL ({}) current \
         WHERE o.workspace_id = $1 AND o.id = ANY ($2) \
         AND l.workspace_id = o.workspace_id AND l.property_id = o.property_id \
         AND (current.id <> o.partners_authorization_id OR current.storage_key <> o.partners_file_key) \
         RETURNING o.id",
        current_authorization("'sale'", "$3")
    );
    let replaced: Vec<Uuid> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(&offers)
        .bind(clock::business_date(clock::now()))
        .fetch_all(&mut *conn)
        .await?;
    let cause = Cause::AuthorizationOrOwner;
    raise_offers(conn, workspace_id, &replaced, None, cause).await
}

/// The copy and then its offer, in the order of ADR 0004. Who asks for an address meanwhile shares the lock of the offer:
/// the line of that reader is either seen below, or made with the property as it is after this transaction.
async fn lock_offers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<Vec<Uuid>, UseCaseError> {
    let offers = sqlx::query_scalar(
        "SELECT o.id FROM properties.site_listings l \
         JOIN properties.catalogue_offers o ON o.workspace_id = l.workspace_id AND o.property_id = l.property_id \
         WHERE l.workspace_id = $1 AND l.property_id = ANY ($2) ORDER BY l.property_id FOR UPDATE",
    );
    let offers = offers.bind(workspace_id).bind(property_ids);
    Ok(offers.fetch_all(conn).await?)
}

/// The offers are already locked. Without `readers`, for all of them.
pub async fn raise_offers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    offer_ids: &[Uuid],
    readers: Option<&[Uuid]>,
    cause: Cause,
) -> Result<(), UseCaseError> {
    let raised: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "UPDATE properties.catalogue_accesses SET epoch = epoch + 1, epoch_cause = $4 \
         WHERE workspace_id = $1 AND offer_id = ANY ($2) \
         AND ($3::uuid[] IS NULL OR reader_workspace_id = ANY ($3)) \
         RETURNING offer_id, reader_workspace_id, epoch",
    )
    .bind(workspace_id)
    .bind(offer_ids)
    .bind(readers)
    .bind(cause.as_str())
    .fetch_all(&mut *conn)
    .await?;
    let events: Vec<OutboxEvent> = raised
        .into_iter()
        .map(|(offer_id, reader_workspace_id, epoch)| {
            let payload = json!({ "offer_id": offer_id, "reader_workspace_id": reader_workspace_id,
                "epoch": epoch, "cause": cause.as_str() });
            OutboxEvent::new(workspace_id, PROPERTY_OFFER_ACCESS_ENDED, payload)
        })
        .collect();
    outbox::publish_all(conn, &events).await
}

#[cfg(test)]
mod tests;
