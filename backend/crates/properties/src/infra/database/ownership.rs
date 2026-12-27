//! What the customers need of the properties a person owns, inside their transaction (ADR 0004).
//! They hold the contact, and the deals when they need them; here the properties are locked by id.

mod arrival;
mod authorizations;
mod copy;
mod departure;
mod lost;
mod original_term;
mod package_erasure;
mod referrals;
mod rentals;

pub use arrival::{
    ArrivedFiles, ArrivingFile, ArrivingPhoto, ArrivingProperty, PropertyArrival, arrive_photo,
    arrive_property, erase_package, hold_package, list_arriving, list_photos_to_arrive,
    open_account, package_people, papers_to_arrive, photo_to_arrive,
};
pub use authorizations::{
    AllAuthorizationsGiven, AuthorizationsGiven, GivenAuthorization, KeptFile, KeptPhotos,
    count_given, count_kept_photos, export_given, list_kept_files,
};
pub use copy::{
    CopiedPropertyFile, PropertyFile, PropertyPackage, PropertyToCopy, files_to_copy, last_copies,
    list_to_copy, package_keys_in_use, people_to_copy, store_package,
};
pub use departure::{
    CaptorLeaving, CapturedProperty, DepartedProperty, captor_leaves, list_captured, list_departed,
    list_only_copies, lock_waiting, on_the_way, wait_for_who_left, waiting_leave,
    would_waiting_leave,
};
pub use lost::{
    FilesOfProperty, PropertyLoss, StoredPropertyFile, accept_losses, files_of_property,
    give_up_file, undo_loss,
};
pub use original_term::{
    KeptOriginals, PropertyFileOutside, PropertyOutside, count_kept_originals, erase_original,
    hold_original, list_originals_due, property_outside,
};
pub use package_erasure::{
    PersonOnTheWay, RentalsOnTheWay, erase_from_packages, has_files_on_the_way, rentals_on_the_way,
};
pub use referrals::{
    ReceivedReferral, ReferralChangeReason, SentReferral, erase_referrer, export_received,
    export_sent,
};
pub use rentals::{
    LandlordMonth, LandlordTerms, PartyAdjustment, PartyMonth, PartyRental, PartyRentalData,
    PartyRentalFile, PendingRental, RentalLink, RentalTransfer, SentRentalFile, TenantMonth,
    TenantReceipt, export_party_rentals, export_rental_transfers, has_pending_money,
    list_party_rental_files, list_party_rentals, list_pending_rentals,
};
use serde::Deserialize;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::{AssertSqlSafe, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::catalogue_epoch::{self, Cause};
use super::photo_row::{self, PhotoRow};
use super::postgres_ad_text_repository;
use super::postgres_property_repository::insert_event;
use super::postgres_registry_number_repository::context;
use super::postgres_side_request_repository::cancel_open;
use super::property_row::{DATA_COLUMNS, PropertyRow, bind_data, columns, placeholders};
use super::site_listing_copy;
use crate::application::repositories::traits::StoredProperty;
use crate::enterprise::entities::{Photo, property_code};
use crate::enterprise::value_objects::{HistoryKind, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_removed: bool,
    /// With its broker, and its page does not open.
    pub has_left: bool,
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
    #[sqlx(json)]
    pub photos: Vec<OwnedPhoto>,
    #[sqlx(json)]
    pub documents: Vec<OwnedDocument>,
}

/// Without the content.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OwnedPhoto {
    pub caption: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub sent_at: OffsetDateTime,
}

/// Without the name of the file, which may have the one of another owner.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OwnedDocument {
    pub kind: String,
    #[serde(with = "time::serde::rfc3339")]
    pub sent_at: OffsetDateTime,
}

#[derive(sqlx::FromRow)]
struct OwnedRow {
    id: Uuid,
    code_number: i32,
    registry_number: Option<Vec<u8>>,
    #[sqlx(flatten)]
    data: OwnedPropertyData,
}

/// Without the removed ones and the ones that left with their broker, which nobody could take the person out of.
pub async fn owns_any(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.owners o JOIN properties.properties p \
         ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 AND p.deleted_at IS NULL \
         AND p.transferred_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(conn)
    .await?)
}

/// An owner, who gave an authorization, who is in a rental or who received a transfer of one, also of a
/// removed property.
pub async fn is_named(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.owners WHERE workspace_id = $1 AND contact_id = $2) \
         OR EXISTS (SELECT 1 FROM properties.authorization_signers WHERE workspace_id = $1 AND contact_id = $2) \
         OR EXISTS (SELECT 1 FROM properties.rental_parties WHERE workspace_id = $1 AND contact_id = $2) \
         OR EXISTS (SELECT 1 FROM properties.rental_month_records WHERE workspace_id = $1 AND contact_id = $2)",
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
    let rows: Vec<(Uuid, i32, String, bool, bool, bool)> = sqlx::query_as(
        "SELECT p.id, p.code_number, p.title, p.deleted_at IS NOT NULL, \
         p.transferred_at IS NOT NULL, EXISTS (SELECT 1 FROM properties.owners other WHERE other.workspace_id = p.workspace_id \
         AND other.property_id = p.id AND other.contact_id <> $2) \
         FROM properties.owners o JOIN properties.properties p \
         ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 ORDER BY p.code_number",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let owned = rows.into_iter().map(
        |(id, code_number, title, is_removed, has_left, has_other_owners)| OwnedProperty {
            id,
            code: property_code(code_number),
            title,
            is_removed,
            has_left,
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
        "SELECT p.*, p.deleted_at IS NOT NULL AS is_removed, o.linked_at, \
         (SELECT coalesce(json_agg(json_build_object('caption', ph.caption, 'sent_at', ph.created_at) \
         ORDER BY ph.position), '[]') FROM properties.photos ph \
         WHERE ph.workspace_id = p.workspace_id AND ph.property_id = p.id) AS photos, \
         (SELECT coalesce(json_agg(json_build_object('kind', d.kind, 'sent_at', d.created_at) \
         ORDER BY d.created_at, d.id), '[]') FROM properties.documents d \
         WHERE d.workspace_id = p.workspace_id AND d.property_id = p.id) AS documents \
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

/// Everybody whom the property names, by id.
pub(super) async fn list_named(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT o.contact_id AS id FROM properties.owners o WHERE o.workspace_id = $1 AND o.property_id = $2 \
         UNION SELECT s.contact_id FROM properties.authorizations a JOIN properties.authorization_signers s \
         ON s.workspace_id = a.workspace_id AND s.authorization_id = a.id \
         WHERE a.workspace_id = $1 AND a.property_id = $2 \
         UNION SELECT t.contact_id FROM properties.rentals r JOIN properties.rental_parties t \
         ON t.workspace_id = r.workspace_id AND t.rental_id = r.id \
         WHERE r.workspace_id = $1 AND r.property_id = $2 \
         UNION SELECT m.contact_id FROM properties.rentals r JOIN properties.rental_month_records m \
         ON m.workspace_id = r.workspace_id AND m.rental_id = r.id \
         WHERE r.workspace_id = $1 AND r.property_id = $2 AND m.contact_id IS NOT NULL ORDER BY id",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_all(conn)
    .await?)
}

/// Also the ones that the person authorized, or whose rental they are in or were paid by, and does not own.
/// Nobody can become an owner, give an authorization or enter a rental meanwhile, because the caller holds the
/// contact.
pub async fn lock_owned(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    lock_linked(conn, workspace_id, &[contact_id], None).await
}

/// All that a departure may change: the ones of the customers it holds, the ones that `leaver` captures, of both
/// sides and also removed, and the ones of others that they asked to change side.
pub async fn lock_for_departure(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    leaver: Uuid,
    contact_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    lock_linked(conn, workspace_id, contact_ids, Some(leaver)).await
}

/// Whether one of the people `contact_ids` owns the property `p`, authorized it, is in a rental of it or was paid
/// by one, in the account $1. From the people to the property: asked of each property, the estimate of a large account
/// was high enough for Postgres to compile the query, and that took 0.1 to 0.2 s for a single person.
fn linked_to(contact_ids: &str) -> String {
    format!(
        "p.id IN (SELECT o.property_id FROM properties.owners o \
         WHERE o.workspace_id = $1 AND o.contact_id = ANY ({contact_ids}) \
         UNION ALL SELECT a.property_id FROM properties.authorization_signers s \
         JOIN properties.authorizations a ON a.workspace_id = s.workspace_id AND a.id = s.authorization_id \
         WHERE s.workspace_id = $1 AND s.contact_id = ANY ({contact_ids}) \
         UNION ALL SELECT r.property_id FROM properties.rental_parties t \
         JOIN properties.rentals r ON r.workspace_id = t.workspace_id AND r.id = t.rental_id \
         WHERE t.workspace_id = $1 AND t.contact_id = ANY ({contact_ids}) \
         UNION ALL SELECT r.property_id FROM properties.rental_month_records m \
         JOIN properties.rentals r ON r.workspace_id = m.workspace_id AND r.id = m.rental_id \
         WHERE m.workspace_id = $1 AND m.contact_id = ANY ({contact_ids}))"
    )
}

/// All in one statement, by id: a second one could wait for who waits for the first.
async fn lock_linked(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
    captor: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let lock = format!(
        "SELECT 1 FROM properties.properties p WHERE p.workspace_id = $1 \
         AND (p.captor_member_id = $3 OR p.id IN (SELECT s.property_id FROM properties.side_requests s \
         WHERE s.workspace_id = $1 AND s.requested_by_member_id = $3 AND s.status = 'open') OR {}) \
         ORDER BY p.id FOR UPDATE",
        linked_to("$2")
    );
    sqlx::query(AssertSqlSafe(lock))
        .bind(workspace_id)
        .bind(contact_ids)
        .bind(captor)
        .execute(conn)
        .await?;
    Ok(())
}

/// The captors of the brokers' own properties, also of removed ones and of the ones that wait to leave, that name any
/// of these people. The caller holds them, so nobody enters another one meanwhile.
pub async fn captors_naming(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT DISTINCT p.captor_member_id FROM properties.properties p \
         WHERE p.workspace_id = $1 AND p.belongs_to = 'captor' AND p.transferred_at IS NULL AND ({})",
        linked_to("$2")
    )))
    .bind(workspace_id)
    .bind(contact_ids)
    .fetch_all(conn)
    .await?)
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

/// What the merged customer owned, authorized and rented becomes of the one that stays. Its only refusal is of a rental
/// in force between the two, and names the property.
pub async fn move_owner(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    [kept, removed]: [Uuid; 2],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    lock_owned(conn, workspace_id, removed).await?;
    rentals::refuse_both_sides(conn, workspace_id, [kept, removed]).await?;
    let mut moved: Vec<Uuid> = sqlx::query_scalar(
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
    let cause = Cause::AuthorizationOrOwner;
    catalogue_epoch::raise(conn, workspace_id, &moved, cause).await?;
    moved.extend(rentals::move_party(conn, workspace_id, [kept, removed]).await?);
    advance(conn, workspace_id, &moved, now).await?;
    referrals::merge(conn, workspace_id, [kept, removed]).await?;
    authorizations::move_signer(conn, workspace_id, [kept, removed]).await
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ErasedProperties {
    pub ids: Vec<Uuid>,
    /// Also of properties that the person did not own.
    pub authorization_ids: Vec<Uuid>,
    /// The files of the rentals that the person was in.
    pub rental_file_ids: Vec<Uuid>,
    /// The files of what was erased, for the caller to delete after the commit.
    pub storage_keys: Vec<String>,
}

/// Takes the person out of every property, and empties the ones that nobody else owns, which are
/// the answer. The rentals of an emptied property stay: they are the proof of who is in them.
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
    // The ones that nobody else owns lose the offer in `empty`.
    let cause = Cause::AuthorizationOrOwner;
    catalogue_epoch::raise(conn, workspace_id, &shared, cause).await?;
    let party = rentals::erase_party(conn, workspace_id, contact_id).await?;
    let changed = [shared.as_slice(), &party.property_ids].concat();
    advance(conn, workspace_id, &changed, now).await?;

    let alone: Vec<Uuid> = left.into_iter().filter(|id| !shared.contains(id)).collect();
    let erased = empty(conn, workspace_id, &alone, now).await?;
    referrals::erase(conn, workspace_id, Some(contact_id), &erased).await?;
    let mut storage_keys = erase_photos(conn, workspace_id, &erased).await?;
    package_erasure::forget_waiting_photos(conn, &erased).await?;
    storage_keys.extend(erase_documents(conn, workspace_id, &erased).await?);
    let (authorization_ids, signed) =
        authorizations::erase_signer(conn, workspace_id, contact_id, &erased).await?;
    storage_keys.extend(signed);
    storage_keys.extend(party.storage_keys);
    Ok(ErasedProperties {
        ids: erased,
        authorization_ids,
        rental_file_ids: party.file_ids,
        storage_keys,
    })
}

/// Only the row stays, without data. Answers the ones that had it.
async fn empty(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, UseCaseError> {
    let rows: Vec<PropertyRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {} FROM properties.properties p \
         WHERE p.workspace_id = $1 AND p.id = ANY ($2) AND p.anonymized_at IS NULL ORDER BY p.id",
        columns()
    )))
    .bind(workspace_id)
    .bind(property_ids)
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
    cancel_open(conn, workspace_id, &erased, None).await?;
    site_listing_copy::erase(conn, workspace_id, &erased).await?;
    postgres_ad_text_repository::erase(conn, workspace_id, &erased).await?;
    Ok(erased)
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
