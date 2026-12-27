//! The original of a property that left with its broker, which the agency keeps for the term (ADR 0004).

use shared_kernel::{Actor, Channel, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::copy::{PropertyToCopy, RENTAL_IN_FORCE};
use super::{empty, erase_documents, erase_photos, referrals};
use crate::application::audit::property_original_erased;
use crate::enterprise::entities::Photo;

/// A file that still waits in the package.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PropertyFileOutside {
    pub storage_key: String,
    pub sha256: Vec<u8>,
    /// The operation goes on without it, if it is not there when it is read.
    pub is_given_up: bool,
    /// The key in the agency, when it was given up because nobody has it.
    pub lost_original: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyOutside {
    pub files: Vec<PropertyFileOutside>,
    /// The keys in the agency of what went on without a file, because nobody had it.
    pub lost_originals: Vec<String>,
}

/// What the term never reaches, because it has no package, or the package was erased.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct KeptOriginals {
    /// The broker had removed it before leaving.
    pub removed: i64,
    /// Emptied, with somebody still in an ended rental of it.
    pub emptied: i64,
    /// With all its data, and no copy outside: it was never made, or it was erased.
    pub whole: i64,
}

/// $1 is the first day that is still inside the term, and $2 until when a package was checked.
fn due() -> String {
    format!(
        "properties.departure_properties d \
         JOIN properties.properties p ON p.workspace_id = d.workspace_id AND p.id = d.property_id \
         JOIN properties.departure_packages k ON k.workspace_id = d.workspace_id AND k.property_id = d.property_id \
         WHERE (d.left_at AT TIME ZONE 'America/Sao_Paulo')::date < $1 AND d.original_erased_at IS NULL \
         AND p.transferred_at IS NOT NULL AND k.checked_at <= $2 AND k.erased_at IS NULL AND NOT {RENTAL_IN_FORCE}"
    )
}

/// The first that left first.
pub async fn list_originals_due(
    conn: &mut PgConnection,
    left_before: Date,
    checked_until: OffsetDateTime,
) -> Result<Vec<PropertyToCopy>, UseCaseError> {
    let due = due();
    let listed = format!(
        "SELECT d.workspace_id, d.departure_id, d.property_id, false AS has_rental_in_force FROM {due} \
         ORDER BY d.left_at, d.property_id"
    );
    Ok(sqlx::query_as(AssertSqlSafe(listed))
        .bind(left_before)
        .bind(checked_until)
        .fetch_all(conn)
        .await?)
}

/// Until the end of the transaction, with its package. False when the term does not reach it any more.
pub async fn hold_original(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    left_before: Date,
    checked_until: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    // The same order as the copy: the arrival only holds the second one.
    for held in [
        "SELECT FROM properties.properties WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
        "SELECT FROM properties.departure_packages WHERE workspace_id = $1 AND property_id = $2 FOR UPDATE",
    ] {
        sqlx::query(held)
            .bind(property.workspace_id)
            .bind(property.property_id)
            .execute(&mut *conn)
            .await?;
    }
    let due = due();
    let is_due = format!(
        "SELECT EXISTS (SELECT FROM {due} AND d.workspace_id = $3 AND d.departure_id = $4 AND d.property_id = $5)"
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(is_due))
        .bind(left_before)
        .bind(checked_until)
        .bind(property.workspace_id)
        .bind(property.departure_id)
        .bind(property.property_id)
        .fetch_one(conn)
        .await?)
}

/// Each file of the property $2 in the agency, with the names that an arrival calls a missing one. A photo is its
/// original: without it, none of the versions arrives.
fn originals() -> String {
    let folder = Photo::FOLDER;
    format!(
        "SELECT f.id AS of_id, ARRAY['photo'] AS names, '{folder}/' || f.file_id || '/original' AS storage_key \
         FROM properties.photos f WHERE f.workspace_id = $1 AND f.property_id = $2 \
         UNION ALL SELECT f.id, ARRAY['document', f.kind], f.storage_key \
         FROM properties.documents f WHERE f.workspace_id = $1 AND f.property_id = $2 \
         UNION ALL SELECT a.id, ARRAY['authorization'], a.storage_key \
         FROM properties.authorizations a WHERE a.workspace_id = $1 AND a.property_id = $2 AND a.storage_key IS NOT NULL \
         UNION ALL SELECT f.id, ARRAY['rental_file', f.kind], f.storage_key \
         FROM properties.rentals r JOIN properties.rental_files f ON f.workspace_id = r.workspace_id AND f.rental_id = r.id \
         WHERE r.workspace_id = $1 AND r.property_id = $2"
    )
}

/// What there is of it outside the agency.
pub async fn property_outside(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    decided_until: OffsetDateTime,
) -> Result<PropertyOutside, UseCaseError> {
    let originals = originals();
    let files = format!(
        "SELECT f.storage_key, f.sha256, l.id IS NOT NULL AS is_given_up, \
         CASE WHEN l.reason = 'lost' THEN o.storage_key END AS lost_original \
         FROM properties.departure_packages k JOIN properties.departure_package_files f ON f.package_id = k.id \
         LEFT JOIN properties.departure_losses l ON l.workspace_id = k.workspace_id AND l.property_id = k.property_id \
         AND l.file_id = f.of_id AND l.ended_at IS NULL AND l.decided_at <= $3 \
         LEFT JOIN ({originals}) AS o ON o.of_id = f.of_id \
         WHERE k.workspace_id = $1 AND k.property_id = $2 AND f.storage_key IS NOT NULL ORDER BY f.id"
    );
    let files = sqlx::query_as(AssertSqlSafe(files))
        .bind(property.workspace_id)
        .bind(property.property_id)
        .bind(decided_until)
        .fetch_all(&mut *conn)
        .await?;
    // A decision ends when it is used. The line without a key says so while the file waits, and then the arrival.
    let lost_originals = format!(
        "SELECT o.storage_key FROM properties.departure_packages k CROSS JOIN ({originals}) AS o \
         WHERE k.workspace_id = $1 AND k.property_id = $2 \
         AND EXISTS (SELECT FROM properties.departure_losses l WHERE l.workspace_id = k.workspace_id \
         AND l.property_id = k.property_id AND l.file_id = o.of_id AND l.reason = 'lost') \
         AND (EXISTS (SELECT FROM properties.departure_package_files f \
         WHERE f.package_id = k.id AND f.of_id = o.of_id AND f.storage_key IS NULL) \
         OR (NOT EXISTS (SELECT FROM properties.departure_package_files f WHERE f.package_id = k.id AND f.of_id = o.of_id) \
         AND EXISTS (SELECT FROM properties.arrivals a WHERE a.package_id = k.id AND a.missing_files && o.names))) \
         ORDER BY o.storage_key"
    );
    let lost_originals = sqlx::query_scalar(AssertSqlSafe(lost_originals))
        .bind(property.workspace_id)
        .bind(property.property_id)
        .fetch_all(conn)
        .await?;
    Ok(PropertyOutside {
        files,
        lost_originals,
    })
}

/// Everything of it, and only the empty row stays, because the deals point to it. The package is not touched. The
/// caller holds its people and called `hold_original`. Answers the files to delete.
pub async fn erase_original(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let (workspace_id, id) = (property.workspace_id, property.property_id);
    empty(conn, workspace_id, &[id], now).await?;
    referrals::erase(conn, workspace_id, None, &[id]).await?;
    let mut storage_keys = erase_photos(conn, workspace_id, &[id]).await?;
    storage_keys.extend(erase_documents(conn, workspace_id, &[id]).await?);
    let of_rentals: Vec<String> = sqlx::query_scalar(
        "SELECT f.storage_key FROM properties.rental_files f \
         JOIN properties.rentals r ON r.workspace_id = f.workspace_id AND r.id = f.rental_id \
         WHERE r.workspace_id = $1 AND r.property_id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    storage_keys.extend(of_rentals);
    // The database takes the other tables of a rental with it, and not the months.
    for erased in [
        "DELETE FROM properties.rental_month_events WHERE workspace_id = $1 \
         AND rental_id IN (SELECT id FROM properties.rentals WHERE workspace_id = $1 AND property_id = $2)",
        "DELETE FROM properties.rental_month_records WHERE workspace_id = $1 \
         AND rental_id IN (SELECT id FROM properties.rentals WHERE workspace_id = $1 AND property_id = $2)",
        "DELETE FROM properties.rental_months WHERE workspace_id = $1 \
         AND rental_id IN (SELECT id FROM properties.rentals WHERE workspace_id = $1 AND property_id = $2)",
        "DELETE FROM properties.rentals WHERE workspace_id = $1 AND property_id = $2",
        "DELETE FROM properties.owners WHERE workspace_id = $1 AND property_id = $2",
        "DELETE FROM properties.authorization_events WHERE workspace_id = $1 \
         AND authorization_id IN (SELECT id FROM properties.authorizations WHERE workspace_id = $1 AND property_id = $2)",
        "DELETE FROM properties.authorization_signers WHERE workspace_id = $1 \
         AND authorization_id IN (SELECT id FROM properties.authorizations WHERE workspace_id = $1 AND property_id = $2)",
    ] {
        let erased = sqlx::query(erased).bind(workspace_id).bind(id);
        erased.execute(&mut *conn).await?;
    }
    let signed: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM properties.authorizations WHERE workspace_id = $1 AND property_id = $2 RETURNING storage_key",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    storage_keys.extend(signed.into_iter().flatten());
    sqlx::query(
        "UPDATE properties.departure_properties SET original_erased_at = $3 \
         WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let actor = Actor::new(Uuid::nil(), workspace_id, Vec::new(), Channel::System);
    outbox::publish(conn, &property_original_erased(&actor, id)?).await?;
    Ok(storage_keys)
}

/// Whose term is over. They stay until there is a rule for them.
pub async fn count_kept_originals(
    conn: &mut PgConnection,
    left_before: Date,
) -> Result<KeptOriginals, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT (SELECT count(*) FROM properties.properties p WHERE p.transferred_at IS NULL \
         AND (p.leaving_since AT TIME ZONE 'America/Sao_Paulo')::date < $1 \
         AND NOT EXISTS (SELECT FROM properties.departure_properties d \
         WHERE d.workspace_id = p.workspace_id AND d.property_id = p.id)) AS removed, \
         count(*) FILTER (WHERE p.anonymized_at IS NOT NULL \
         AND EXISTS (SELECT FROM properties.rentals r JOIN properties.rental_parties t \
         ON t.workspace_id = r.workspace_id AND t.rental_id = r.id \
         WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id)) AS emptied, \
         count(*) FILTER (WHERE p.anonymized_at IS NULL) AS whole \
         FROM properties.departure_properties d \
         JOIN properties.properties p ON p.workspace_id = d.workspace_id AND p.id = d.property_id \
         WHERE (d.left_at AT TIME ZONE 'America/Sao_Paulo')::date < $1 \
         AND NOT EXISTS (SELECT FROM properties.departure_packages k \
         WHERE k.workspace_id = p.workspace_id AND k.property_id = p.id AND k.erased_at IS NULL)",
    )
    .bind(left_before)
    .fetch_one(conn)
    .await?)
}
