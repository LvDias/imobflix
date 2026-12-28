//! The copy of a property that left with its broker, outside what the agency reads (ADR 0004).

use std::collections::BTreeMap;

use serde::Serialize;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::types::Json;
use sqlx::{AssertSqlSafe, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::lost::{end_every_loss, given_up};
use crate::enterprise::entities::Photo;
use crate::enterprise::value_objects::{HistoryKind, MAX_VERSIONS_BYTES, Section};
use crate::infra::database::departure_columns::DECIDED;
use crate::infra::database::postgres_registry_number_repository::context;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct PropertyToCopy {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub property_id: Uuid,
    /// It waits: whether a rental in force goes with the broker was not decided.
    pub has_rental_in_force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyFile {
    pub kind: String,
    pub of_id: Uuid,
    /// Of a version of a photo.
    pub width: Option<i32>,
    /// None: it may be of somebody who does not go, so only the line does.
    pub storage_key: Option<String>,
    pub content_type: String,
    /// An estimate for a version of a photo.
    pub size_bytes: i64,
    /// Recorded when it was sent, of the original of a photo.
    pub sha256: Option<Vec<u8>>,
    /// The operation goes on without it, when it is not there.
    pub is_given_up: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedPropertyFile {
    pub id: Uuid,
    pub file: PropertyFile,
    pub storage_key: String,
    pub sha256: Vec<u8>,
    pub size_bytes: i64,
}

/// Of a property `p` and its row `d`. A photo that is not ready yet would go without its versions.
const WAITS: &str = "p.workspace_id = d.workspace_id AND p.id = d.property_id AND d.left_at IS NOT NULL \
     AND p.transferred_at IS NOT NULL AND p.anonymized_at IS NULL AND d.original_erased_at IS NULL \
     AND NOT EXISTS (SELECT FROM properties.departure_packages k \
     WHERE k.workspace_id = p.workspace_id AND k.property_id = p.id) \
     AND NOT EXISTS (SELECT FROM properties.photos f \
     WHERE f.workspace_id = p.workspace_id AND f.property_id = p.id AND f.status = 'preparing')";

pub(super) const RENTAL_IN_FORCE: &str = "EXISTS (SELECT FROM properties.rentals r \
     WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id AND r.ended_on IS NULL)";

/// Everyone in the property $2, by what they are in it. An account that arrives finds them here, never in the content.
const PEOPLE: &str = "SELECT o.contact_id, 'owner' AS role, o.property_id AS of_id FROM properties.owners o \
     WHERE o.workspace_id = $1 AND o.property_id = $2 \
     UNION ALL SELECT s.contact_id, 'signer', a.id FROM properties.authorizations a \
     JOIN properties.authorization_signers s ON s.workspace_id = a.workspace_id AND s.authorization_id = a.id \
     WHERE a.workspace_id = $1 AND a.property_id = $2 \
     UNION ALL SELECT t.contact_id, t.role, r.id FROM properties.rentals r \
     JOIN properties.rental_parties t ON t.workspace_id = r.workspace_id AND t.rental_id = r.id \
     WHERE r.workspace_id = $1 AND r.property_id = $2 \
     UNION ALL SELECT m.contact_id, 'receiver', m.id FROM properties.rentals r \
     JOIN properties.rental_month_records m ON m.workspace_id = r.workspace_id AND m.rental_id = r.id \
     WHERE r.workspace_id = $1 AND r.property_id = $2 AND m.contact_id IS NOT NULL";

/// Of an authorization `a`: how many who gave it do not go.
const MISSING_SIGNERS: &str = "(SELECT count(*) FROM properties.authorization_signers s \
     WHERE s.workspace_id = a.workspace_id AND s.authorization_id = a.id AND s.contact_id <> ALL ($3))";

/// Of an authorization `a`: who gave it goes. With nobody, it is the paper of who stays or was erased.
const IS_GIVEN: &str = "EXISTS (SELECT FROM properties.authorization_signers s \
     WHERE s.workspace_id = a.workspace_id AND s.authorization_id = a.id AND s.contact_id = ANY ($3))";

/// Of a rental `r`: how many of its parties do not go.
const MISSING_PARTIES: &str = "(SELECT count(DISTINCT t.contact_id) FROM properties.rental_parties t \
     WHERE t.workspace_id = r.workspace_id AND t.rental_id = r.id AND t.contact_id <> ALL ($3))";

/// Of a rental `r`: what was typed by hand and its files may speak of somebody who does not go, as in `erase_party`.
fn has_lost_someone() -> String {
    format!(
        "(r.anonymized_parties > 0 OR {MISSING_PARTIES} > 0 OR EXISTS (SELECT FROM properties.rental_month_records m \
         WHERE m.workspace_id = r.workspace_id AND m.rental_id = r.id AND m.contact_id <> ALL ($3)))"
    )
}

/// The columns of the row `alias` that the copy takes. A new one waits until somebody decides it.
fn picked(table: &str, alias: &str) -> String {
    format!(
        "(SELECT coalesce(jsonb_object_agg(e.key, e.value), '{{}}'::jsonb) FROM jsonb_each(to_jsonb({alias})) AS e \
         WHERE ($4::jsonb -> '{table}') ? e.key)"
    )
}

fn columns() -> Json<BTreeMap<&'static str, Vec<&'static str>>> {
    // Who is in what is only in `departure_package_people`: erasing somebody never opens the content.
    let taken = DECIDED.iter().map(|decided| {
        let columns = [decided.goes, decided.goes_on_a_condition];
        let columns = columns.into_iter().flat_map(str::split_whitespace);
        let columns = columns.filter(|column| *column != "contact_id");
        (decided.table, columns.collect())
    });
    Json(taken.collect())
}

/// What a line of a file never says: where it was, and what the copy has of its own.
const OF_THE_COPY: &str = "'{storage_key,file_id,sha256,size_bytes}'::text[]";

/// By when they left. The ones with a rental in force come too, to be counted.
pub async fn list_to_copy(conn: &mut PgConnection) -> Result<Vec<PropertyToCopy>, UseCaseError> {
    let waiting = format!(
        "SELECT d.workspace_id, d.departure_id, d.property_id, {RENTAL_IN_FORCE} AS has_rental_in_force \
         FROM properties.departure_properties d, properties.properties p WHERE {WAITS} \
         ORDER BY d.left_at, d.property_id"
    );
    Ok(sqlx::query_as(AssertSqlSafe(waiting))
        .fetch_all(conn)
        .await?)
}

/// Each person in the property, and whether they own it.
pub async fn people_to_copy(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
    let people = format!(
        "SELECT contact_id, bool_or(role = 'owner') FROM ({PEOPLE}) AS person GROUP BY contact_id ORDER BY contact_id"
    );
    Ok(sqlx::query_as(AssertSqlSafe(people))
        .bind(workspace_id)
        .bind(property_id)
        .fetch_all(conn)
        .await?)
}

#[derive(sqlx::FromRow)]
pub(super) struct FileRow {
    kind: String,
    of_id: Uuid,
    width: Option<i32>,
    storage_key: Option<String>,
    content_type: String,
    size_bytes: i64,
    sha256: Option<Vec<u8>>,
    details: String,
}

impl FileRow {
    pub(super) fn file(&self, given_up: &[Uuid]) -> PropertyFile {
        PropertyFile {
            kind: self.kind.clone(),
            of_id: self.of_id,
            width: self.width,
            storage_key: self.storage_key.clone(),
            content_type: self.content_type.clone(),
            size_bytes: self.size_bytes,
            sha256: self.sha256.clone(),
            is_given_up: given_up.contains(&self.of_id),
        }
    }
}

pub(super) async fn read_files(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    going: &[Uuid],
) -> Result<Vec<FileRow>, UseCaseError> {
    let photo = picked("photos", "f");
    let document = picked("documents", "f");
    let authorization = picked("authorizations", "a");
    let rental_file = picked("rental_files", "f");
    let folder = Photo::FOLDER;
    let lost = has_lost_someone();
    // The logo of the agency stays: only the original goes, and it is prepared where it arrives.
    let prepared_there = format!(
        "CASE WHEN f.logo_version > 0 THEN jsonb_build_object('status', 'preparing', 'version_widths', '[]'::jsonb, \
         'version_heights', '[]'::jsonb, 'versions_bytes', {MAX_VERSIONS_BYTES}) ELSE '{{}}'::jsonb END"
    );
    let files = format!(
        "SELECT 'photo' AS kind, f.id AS of_id, NULL::int AS width, '{folder}/' || f.file_id || '/original' AS storage_key, \
         f.content_type, f.size_bytes, f.sha256, ({photo} - {OF_THE_COPY} || {prepared_there})::text AS details FROM properties.photos f \
         WHERE f.workspace_id = $1 AND f.property_id = $2 \
         UNION ALL SELECT 'photo_version', f.id, v.width, '{folder}/' || f.file_id || '/' || v.width || '.webp', \
         'image/webp', f.versions_bytes / cardinality(f.version_widths), NULL, jsonb_build_object('height', v.height)::text \
         FROM properties.photos f CROSS JOIN LATERAL unnest(f.version_widths, f.version_heights) AS v (width, height) \
         WHERE f.workspace_id = $1 AND f.property_id = $2 AND f.status = 'ready' AND f.logo_version = 0 \
         UNION ALL SELECT 'document', f.id, NULL, f.storage_key, f.content_type, f.size_bytes, NULL, \
         ({document} - {OF_THE_COPY})::text FROM properties.documents f WHERE f.workspace_id = $1 AND f.property_id = $2 \
         UNION ALL SELECT 'authorization', a.id, NULL, CASE WHEN NOT lost.is_lost THEN a.storage_key END, \
         a.content_type, a.size_bytes, NULL, CASE WHEN lost.is_lost THEN '{{}}' ELSE (SELECT jsonb_object_agg(e.key, e.value) \
         FROM jsonb_each({authorization}) AS e WHERE e.key IN ('content_type', 'file_name', 'sent_at'))::text END \
         FROM properties.authorizations a \
         CROSS JOIN LATERAL (SELECT a.anonymized_signers > 0 OR {MISSING_SIGNERS} > 0 AS is_lost) AS lost \
         WHERE a.workspace_id = $1 AND a.property_id = $2 AND a.storage_key IS NOT NULL AND {IS_GIVEN} \
         UNION ALL SELECT 'rental_file', f.id, NULL, CASE WHEN NOT lost.is_lost THEN f.storage_key END, \
         f.content_type, f.size_bytes, NULL, \
         (jsonb_build_object('rental_id', r.id) || CASE WHEN lost.is_lost THEN jsonb_build_object('kind', f.kind) \
         ELSE {rental_file} - {OF_THE_COPY} END)::text FROM properties.rentals r \
         JOIN properties.rental_files f ON f.workspace_id = r.workspace_id AND f.rental_id = r.id \
         CROSS JOIN LATERAL (SELECT {lost} AS is_lost) AS lost WHERE r.workspace_id = $1 AND r.property_id = $2 \
         ORDER BY 1, 2, 3"
    );
    Ok(sqlx::query_as(AssertSqlSafe(files))
        .bind(property.workspace_id)
        .bind(property.property_id)
        .bind(going)
        .bind(columns())
        .fetch_all(conn)
        .await?)
}

pub async fn files_to_copy(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    going: &[Uuid],
    decided_until: OffsetDateTime,
) -> Result<Vec<PropertyFile>, UseCaseError> {
    let files = read_files(&mut *conn, property, going).await?;
    let given_up = given_up(conn, property, decided_until).await?;
    Ok(files.iter().map(|row| row.file(&given_up)).collect())
}

/// Everything but the people and the files, and the registry number apart, still encrypted.
async fn read_content(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    going: &[Uuid],
) -> Result<(String, Option<Vec<u8>>), UseCaseError> {
    let apart = [Section::Captor, Section::Side, Section::Referral];
    let [captor, side, referral] = apart.map(Section::as_str);
    let updated = HistoryKind::Updated.as_str();
    let status_changed = HistoryKind::StatusChanged.as_str();
    let lost = has_lost_someone();
    let list = |rows: String| format!("coalesce((SELECT jsonb_agg({rows}), '[]'::jsonb)");
    let history = list(format!(
        "CASE WHEN h.changed_by_member_id = p.captor_member_id \
         OR (h.changed_by_member_id IS NULL AND h.kind = '{status_changed}') \
         THEN {} || jsonb_build_object('sections', own.sections) \
         ELSE {} - '{{from_status,to_status,sections}}'::text[] END ORDER BY h.changed_at, h.id) \
         FROM properties.history h CROSS JOIN LATERAL (SELECT ARRAY(SELECT one FROM unnest(h.sections) AS one \
         WHERE one NOT IN ('{captor}', '{side}', '{referral}')) AS sections) AS own \
         WHERE h.workspace_id = p.workspace_id AND h.property_id = p.id \
         AND (h.kind <> '{updated}' OR cardinality(own.sections) > 0)",
        picked("history", "h"),
        picked("history", "h"),
    ));
    let prices = list(format!(
        "CASE WHEN c.changed_by_member_id = p.captor_member_id THEN {} \
         ELSE {} - '{{from_cents,to_cents}}'::text[] END ORDER BY c.changed_at, c.id) \
         FROM properties.price_changes c WHERE c.workspace_id = p.workspace_id AND c.property_id = p.id",
        picked("price_changes", "c"),
        picked("price_changes", "c"),
    ));
    let authorization_events = list(format!(
        "{} ORDER BY e.occurred_at, e.id) FROM properties.authorization_events e \
         WHERE e.workspace_id = a.workspace_id AND e.authorization_id = a.id",
        picked("authorization_events", "e"),
    ));
    let authorizations = list(format!(
        "({} - '{{content_type,file_name,sent_at,size_bytes,storage_key}}'::text[]) || jsonb_build_object('id', a.id, \
         'anonymized_signers', a.anonymized_signers + {MISSING_SIGNERS}, 'events', {authorization_events}) ORDER BY a.id) \
         FROM properties.authorizations a \
         WHERE a.workspace_id = p.workspace_id AND a.property_id = p.id AND {IS_GIVEN}",
        picked("authorizations", "a"),
    ));
    let of_rental = |table: &str, id: &str, order: &str| {
        let line = picked(table, "x");
        list(format!(
            "{line}{id} ORDER BY {order}) FROM properties.{table} x \
             WHERE x.workspace_id = r.workspace_id AND x.rental_id = r.id"
        ))
    };
    let with_id = " || jsonb_build_object('id', x.id)";
    let adjustments = of_rental("rental_adjustments", with_id, "x.created_at, x.id");
    let controls = of_rental("rental_controls", "", "x.created_at");
    let earlier = of_rental("rental_earlier_amounts", "", "x.position");
    let events = of_rental("rental_events", "", "x.occurred_at, x.id");
    let months = of_rental("rental_months", "", "x.month");
    let records = of_rental("rental_month_records", with_id, "x.created_at, x.id");
    let month_events = of_rental("rental_month_events", "", "x.occurred_at, x.id");
    let rentals = list(format!(
        "({} - CASE WHEN {lost} THEN '{{adjustment_index,ending_reason}}'::text[] ELSE '{{}}'::text[] END) \
         || jsonb_build_object('id', r.id, 'anonymized_parties', r.anonymized_parties + {MISSING_PARTIES}, \
         'adjustments', {adjustments}, 'controls', {controls}, 'earlier_amounts', {earlier}, 'events', {events}, 'months', {months}, \
         'records', {records}, 'month_events', {month_events}) ORDER BY r.id) \
         FROM properties.rentals r WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id",
        picked("rentals", "r"),
    ));
    let content = format!(
        "SELECT jsonb_build_object('data', {} - 'registry_number', 'history', {history}, 'price_changes', {prices}, \
         'authorizations', {authorizations}, 'rentals', {rentals})::text, p.registry_number \
         FROM properties.properties p WHERE p.workspace_id = $1 AND p.id = $2",
        picked("properties", "p"),
    );
    Ok(sqlx::query_as(AssertSqlSafe(content))
        .bind(property.workspace_id)
        .bind(property.property_id)
        .bind(going)
        .bind(columns())
        .fetch_one(conn)
        .await?)
}

/// Copies already read back, of the files that `files_to_copy` said. Only one that was given up may have none.
pub struct PropertyPackage<'a> {
    pub property: &'a PropertyToCopy,
    /// Everyone in the property, whom the caller holds.
    pub held: &'a [Uuid],
    /// Of them, who goes with the broker.
    pub going: &'a [Uuid],
    pub files: &'a [CopiedPropertyFile],
    /// The losses decided until then already hold.
    pub decided_until: OffsetDateTime,
    pub now: OffsetDateTime,
}

/// The whole package or nothing, with everything read again under the lock of the property. False when it no
/// longer waits, or when a person or a file of it changed while the files were copied.
pub async fn store_package(
    conn: &mut PgConnection,
    encryption: &Encryption,
    package: PropertyPackage<'_>,
) -> Result<bool, UseCaseError> {
    let PropertyPackage {
        property,
        held,
        going,
        files,
        decided_until,
        now,
    } = package;
    let PropertyToCopy {
        workspace_id,
        departure_id,
        property_id,
        ..
    } = *property;
    sqlx::query("SELECT FROM properties.properties WHERE workspace_id = $1 AND id = $2 FOR UPDATE")
        .bind(workspace_id)
        .bind(property_id)
        .execute(&mut *conn)
        .await?;
    let still_waits = format!(
        "SELECT EXISTS (SELECT FROM properties.departure_properties d, properties.properties p WHERE {WAITS} \
         AND d.workspace_id = $1 AND d.property_id = $2 AND d.departure_id = $3 AND NOT {RENTAL_IN_FORCE})"
    );
    let still_waits: bool = sqlx::query_scalar(AssertSqlSafe(still_waits))
        .bind(workspace_id)
        .bind(property_id)
        .bind(departure_id)
        .fetch_one(&mut *conn)
        .await?;
    let people = people_to_copy(&mut *conn, workspace_id, property_id).await?;
    if !still_waits || people.iter().any(|(id, _)| !held.contains(id)) {
        return Ok(false);
    }
    let found = read_files(&mut *conn, property, going).await?;
    let given_up = given_up(&mut *conn, property, decided_until).await?;
    let copied = |row: &FileRow| {
        let file = row.file(&given_up);
        files.iter().find(|copied| copied.file == file)
    };
    let is_settled = |row: &FileRow| {
        row.storage_key.is_none() || given_up.contains(&row.of_id) || copied(row).is_some()
    };
    let taken = found.iter().filter(|row| copied(row).is_some()).count();
    if taken != files.len() || !found.iter().all(is_settled) {
        return Ok(false);
    }

    let id = Uuid::now_v7();
    let (content, registry_number) = read_content(&mut *conn, property, going).await?;
    let registry_number = registry_number
        .map(|sealed| encryption.decrypt(&context(property_id), &sealed))
        .transpose()?;
    // As text: a number of the database would lose digits on the way through a float.
    let content = format!(
        "{{\"registry_number\":{},\"property\":{content}}}",
        written(&registry_number)?
    );
    sqlx::query(
        "INSERT INTO properties.departure_packages (id, workspace_id, departure_id, property_id, content, checked_at) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(departure_id)
    .bind(property_id)
    .bind(encryption.encrypt(&format!("properties.departure_package:{id}"), &content)?)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let people = format!(
        "INSERT INTO properties.departure_package_people (workspace_id, package_id, contact_id, role, of_id) \
         SELECT $1, $4, contact_id, role, of_id FROM ({PEOPLE}) AS person WHERE contact_id = ANY ($3)"
    );
    sqlx::query(AssertSqlSafe(people))
        .bind(workspace_id)
        .bind(property_id)
        .bind(going)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO properties.departure_package_rentals (workspace_id, package_id, rental_id, ended_on) \
         SELECT workspace_id, $3, id, ended_on FROM properties.rentals WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    for row in &found {
        let copy = copied(row);
        let file_id = copy.map_or_else(Uuid::now_v7, |copy| copy.id);
        let sealed = format!("properties.departure_package_file:{file_id}");
        sqlx::query(
            "INSERT INTO properties.departure_package_files (id, workspace_id, package_id, kind, of_id, width, \
             details, storage_key, sha256, size_bytes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(file_id)
        .bind(workspace_id)
        .bind(id)
        .bind(&row.kind)
        .bind(row.of_id)
        .bind(row.width)
        .bind(encryption.encrypt(&sealed, &row.details)?)
        .bind(copy.map(|copy| &copy.storage_key))
        .bind(copy.map(|copy| &copy.sha256))
        .bind(copy.map(|copy| copy.size_bytes))
        .execute(&mut *conn)
        .await?;
    }
    end_every_loss(conn, property, now).await?;
    Ok(true)
}

fn written(value: &impl Serialize) -> Result<String, UseCaseError> {
    serde_json::to_string(value)
        .map_err(|_| UseCaseError::Internal("a package could not be written".into()))
}

/// Each person in a property that left or waits to leave, and when the last copy of theirs was checked. None:
/// one has no copy yet. One emptied before its copy never gets one, and does not count.
pub async fn last_copies(
    conn: &mut PgConnection,
    workspace_id: Option<Uuid>,
) -> Result<Vec<(Uuid, Option<OffsetDateTime>)>, UseCaseError> {
    let people = PEOPLE
        .replace("$1", "d.workspace_id")
        .replace("$2", "d.property_id");
    let copies = format!(
        "SELECT person.contact_id, CASE WHEN bool_and(k.id IS NOT NULL) THEN max(k.checked_at) END \
         FROM properties.departure_properties d \
         JOIN properties.properties p ON p.workspace_id = d.workspace_id AND p.id = d.property_id \
         LEFT JOIN properties.departure_packages k ON k.workspace_id = d.workspace_id AND k.property_id = d.property_id \
         CROSS JOIN LATERAL (SELECT contact_id FROM ({people}) AS named \
         UNION SELECT q.contact_id FROM properties.departure_package_people q \
         WHERE q.workspace_id = k.workspace_id AND q.package_id = k.id) AS person \
         WHERE ($1::uuid IS NULL OR d.workspace_id = $1) AND (k.id IS NOT NULL OR p.anonymized_at IS NULL) \
         GROUP BY person.contact_id"
    );
    Ok(sqlx::query_as(AssertSqlSafe(copies))
        .bind(workspace_id)
        .fetch_all(conn)
        .await?)
}

/// Of the copies of one departure.
pub async fn package_keys_in_use(
    conn: &mut PgConnection,
    departure_id: Uuid,
    keys: &[String],
) -> Result<Vec<String>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT f.storage_key FROM properties.departure_package_files f \
         JOIN properties.departure_packages k ON k.id = f.package_id \
         WHERE k.departure_id = $1 AND f.storage_key = ANY ($2)",
    )
    .bind(departure_id)
    .bind(keys)
    .fetch_all(conn)
    .await?)
}
