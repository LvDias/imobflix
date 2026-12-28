//! The property in the individual account of the broker who left, from its package (ADR 0004).

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use shared_kernel::{Actor, AuditChanges, Channel, Encryption, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::lost::end_losses;
use crate::application::audit::property_arrived;
use crate::application::ports::PhotoSpace;
use crate::enterprise::entities::{Authorization, Document, Photo, PhotoRecord, RentalFile};
use crate::enterprise::value_objects::{
    ArrivedAuthorization, PhotoOwner, PhotoStatus, PhotoType, PhotoVersion, RegistryNumber,
};
use crate::infra::database::departure_columns::DECIDED;
use crate::infra::database::postgres_photo_repository::{
    hold_space, insert_photo, lock_owner_for_job,
};
use crate::infra::database::postgres_property_repository::next_code;
use crate::infra::database::postgres_registry_number_repository::{context, search_hash};
use crate::infra::database::property_row::stored;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct ArrivingProperty {
    pub package_id: Uuid,
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    /// In the account it left.
    pub property_id: Uuid,
    /// It arrived, and some photos did not.
    pub arrived_as: Option<Uuid>,
}

/// From the folder of the departure to the one of the new account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivingFile {
    pub id: Uuid,
    pub storage_key: String,
    pub new_key: String,
    pub sha256: Vec<u8>,
    pub content_type: String,
}

/// By when they were checked.
pub async fn list_arriving(conn: &mut PgConnection) -> Result<Vec<ArrivingProperty>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT k.id AS package_id, k.workspace_id, k.departure_id, k.property_id, k.arrived_as \
         FROM properties.departure_packages k WHERE k.content IS NOT NULL OR (k.arrived_as IS NOT NULL \
         AND EXISTS (SELECT FROM properties.departure_package_files f WHERE f.package_id = k.id)) \
         ORDER BY k.checked_at, k.id",
    )
    .fetch_all(conn)
    .await?)
}

/// Each person who goes with it, and whether they own it.
pub async fn package_people(
    conn: &mut PgConnection,
    package_id: Uuid,
) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT contact_id, bool_or(role = 'owner') FROM properties.departure_package_people \
         WHERE package_id = $1 GROUP BY contact_id ORDER BY contact_id",
    )
    .bind(package_id)
    .fetch_all(conn)
    .await?)
}

/// False: it was erased, or another run delivered it.
pub async fn hold_package(conn: &mut PgConnection, package_id: Uuid) -> Result<bool, UseCaseError> {
    let held: Option<bool> = sqlx::query_scalar(
        "SELECT content IS NOT NULL FROM properties.departure_packages WHERE id = $1 FOR UPDATE",
    )
    .bind(package_id)
    .fetch_optional(conn)
    .await?;
    Ok(held.unwrap_or_default())
}

/// Before any file is copied there: the cleanup only looks at an account with a counter, and this may be its first
/// property.
pub async fn open_account(conn: &mut PgConnection, workspace_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO properties.code_counters (workspace_id, last_number) VALUES ($1, 0) ON CONFLICT DO NOTHING",
    )
    .bind(workspace_id)
    .execute(conn)
    .await?;
    Ok(())
}

fn opened<T: DeserializeOwned>(
    encryption: &Encryption,
    context: &str,
    content: &[u8],
) -> Result<T, UseCaseError> {
    serde_json::from_str(&encryption.decrypt(context, content)?)
        .map_err(|_| UseCaseError::Internal("a package could not be read".into()))
}

#[derive(sqlx::FromRow)]
pub(super) struct PackedRow {
    pub id: Uuid,
    pub kind: String,
    pub of_id: Uuid,
    width: Option<i32>,
    details: Vec<u8>,
    pub storage_key: Option<String>,
    sha256: Option<Vec<u8>>,
    size_bytes: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Details {
    file_name: Option<String>,
    content_type: Option<String>,
    pub kind: Option<String>,
    sent_at: Option<String>,
    caption: Option<String>,
    status: Option<String>,
    position: i16,
    versions_bytes: i64,
    height: u32,
}

impl PackedRow {
    pub fn details(&self, encryption: &Encryption) -> Result<Details, UseCaseError> {
        let context = format!("properties.departure_package_file:{}", self.id);
        opened(encryption, &context, &self.details)
    }

    fn arriving(&self, new_key: String, content_type: &str) -> Option<ArrivingFile> {
        Some(ArrivingFile {
            id: self.id,
            storage_key: self.storage_key.clone()?,
            new_key,
            sha256: self.sha256.clone()?,
            content_type: content_type.into(),
        })
    }
}

pub(super) async fn packed_files(
    conn: &mut PgConnection,
    package_id: Uuid,
    kinds: &[&str],
) -> Result<Vec<PackedRow>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT id, kind, of_id, width, details, storage_key, sha256, size_bytes \
         FROM properties.departure_package_files WHERE package_id = $1 AND kind = ANY ($2) ORDER BY id",
    )
    .bind(package_id)
    .bind(kinds)
    .fetch_all(conn)
    .await?)
}

const PAPERS: [&str; 3] = ["document", "authorization", "rental_file"];
const PHOTO: [&str; 2] = ["photo", "photo_version"];

/// All but the photos. The key is born here, and the cleanup erases in an hour a file that nothing points to.
pub async fn papers_to_arrive(
    conn: &mut PgConnection,
    encryption: &Encryption,
    package_id: Uuid,
) -> Result<Vec<ArrivingFile>, UseCaseError> {
    let mut papers = Vec::new();
    for row in packed_files(conn, package_id, &PAPERS).await? {
        let folder = match row.kind.as_str() {
            "document" => Document::FOLDER,
            "authorization" => Authorization::FOLDER,
            _ => RentalFile::FOLDER,
        };
        let old_key = row.storage_key.as_deref().unwrap_or_default();
        let ending = old_key.rsplit('.').next().unwrap_or_default();
        let new_key = format!("{folder}/{}.{ending}", Uuid::now_v7());
        let content_type = row.details(encryption)?.content_type.unwrap_or_default();
        papers.extend(row.arriving(new_key, &content_type));
    }
    Ok(papers)
}

pub struct PropertyArrival<'a> {
    pub arriving: &'a ArrivingProperty,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
    /// Whether an authorization was given to them, and not to the agency.
    pub broker_name: &'a str,
    /// Who arrived: the record there of each one in the account it left.
    pub linked: &'a [(Uuid, Uuid)],
    pub papers: &'a [ArrivingFile],
    pub now: OffsetDateTime,
}

/// What the caller erases once the transaction ends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArrivedFiles {
    /// Copied to the new account, and nothing points to them.
    pub unused: Vec<String>,
    /// Of the package.
    pub delivered: Vec<String>,
}

#[derive(Deserialize)]
struct Packaged {
    registry_number: Option<String>,
    property: PackagedProperty,
}

#[derive(Deserialize)]
struct PackagedProperty {
    authorizations: Vec<PackagedPart>,
    rentals: Vec<PackagedPart>,
}

/// Only its ids: the rest goes to the database as it was written, where no number passes through a float.
#[derive(Deserialize)]
struct PackagedPart {
    id: Uuid,
    #[serde(default)]
    adjustments: Vec<PackagedPart>,
    #[serde(default)]
    records: Vec<PackagedPart>,
}

fn ids_of(part: &PackagedPart) -> Vec<Uuid> {
    let inside = part.adjustments.iter().chain(&part.records);
    std::iter::once(part.id)
        .chain(inside.map(|part| part.id))
        .collect()
}

/// `lost`: who is in the package and did not arrive.
const GIVEN: &str = "WITH given AS (SELECT $1::uuid AS package_id, $2::uuid AS workspace_id, $3::uuid AS property_id, \
     $4::uuid AS member_id, $5::timestamptz AS now, $6::text::jsonb -> 'property' AS content), \
     ids AS (SELECT * FROM unnest($7::uuid[], $8::uuid[]) AS one (old_id, new_id)), \
     people AS (SELECT * FROM unnest($9::uuid[], $10::uuid[]) AS one (old_id, new_id)), \
     named AS (SELECT q.contact_id, q.role, q.of_id FROM properties.departure_package_people q, given \
     WHERE q.package_id = given.package_id), \
     lost AS (SELECT * FROM named WHERE NOT EXISTS (SELECT FROM people WHERE people.old_id = named.contact_id)) ";

/// Each `r` is a line of the list `list` of the property, with the id it had.
fn of_property(table: &str, list: &str) -> String {
    format!(
        "given CROSS JOIN LATERAL jsonb_array_elements(given.content -> '{list}') AS one (value) \
         CROSS JOIN LATERAL jsonb_populate_record(NULL::properties.{table}, one.value) AS r"
    )
}

/// Each `r` is a line of the list `list` of a rental or an authorization, and `part.new_id` is that one. It is chosen
/// first (`OFFSET 0`): joined after its lines, Postgres keeps a copy of the whole rental with each of them, and one of 30
/// years took more than 1 GB.
fn of_part(parts: &str, table: &str, list: &str) -> String {
    format!(
        "given CROSS JOIN LATERAL (SELECT ids.new_id, whole.value -> '{list}' AS lines \
         FROM jsonb_array_elements(given.content -> '{parts}') AS whole (value) \
         JOIN ids ON ids.old_id = (whole.value ->> 'id')::uuid OFFSET 0) AS part \
         CROSS JOIN LATERAL jsonb_array_elements(part.lines) AS one (value) \
         CROSS JOIN LATERAL jsonb_populate_record(NULL::properties.{table}, one.value) AS r"
    )
}

/// Every column that the copy took, as it was, and `own`: what is decided here, also instead of one of them.
fn arrives(table: &str, own: &[(&str, &str)], from: &str) -> String {
    let decided = DECIDED.iter().filter(|decided| decided.table == table);
    let columns = decided.flat_map(|decided| [decided.goes, decided.goes_on_a_condition]);
    let columns = columns.flat_map(str::split_whitespace).filter(|column| {
        *column != "contact_id" && !own.iter().any(|(decided, _)| decided == column)
    });
    let columns: Vec<&str> = columns.collect();
    let names = columns
        .iter()
        .copied()
        .chain(own.iter().map(|(name, _)| *name));
    let names: Vec<&str> = names.collect();
    let values = columns.iter().map(|column| format!("r.{column}"));
    let values = values.chain(own.iter().map(|(_, value)| (*value).to_owned()));
    let values: Vec<String> = values.collect();
    format!(
        "{GIVEN} INSERT INTO properties.{table} ({}) SELECT {} FROM {from}",
        names.join(", "),
        values.join(", ")
    )
}

macro_rules! given {
    ($query:expr, $given:expr) => {
        $query
            .bind($given.package_id)
            .bind($given.workspace_id)
            .bind($given.property_id)
            .bind($given.member_id)
            .bind($given.now)
            .bind(&$given.content)
            .bind(&$given.old_ids)
            .bind(&$given.new_ids)
            .bind(&$given.old_people)
            .bind(&$given.new_people)
    };
}

struct Given {
    package_id: Uuid,
    workspace_id: Uuid,
    property_id: Uuid,
    member_id: Uuid,
    now: OffsetDateTime,
    content: String,
    old_ids: Vec<Uuid>,
    new_ids: Vec<Uuid>,
    old_people: Vec<Uuid>,
    new_people: Vec<Uuid>,
}

impl Given {
    async fn run(&self, conn: &mut PgConnection, sql: String) -> Result<(), UseCaseError> {
        given!(sqlx::query(AssertSqlSafe(sql)), self)
            .execute(conn)
            .await?;
        Ok(())
    }
}

/// Writes the property in the individual account, without its photos, and empties its package. The caller holds the
/// package and the records it links. No event of a new property, price or rental comes from here.
pub async fn arrive_property(
    conn: &mut PgConnection,
    encryption: &Encryption,
    arrival: PropertyArrival<'_>,
) -> Result<ArrivedFiles, UseCaseError> {
    let PropertyArrival {
        arriving,
        workspace_id,
        member_id,
        broker_name,
        linked,
        papers,
        now,
    } = arrival;
    let package_id = arriving.package_id;
    let sealed: Vec<u8> =
        sqlx::query_scalar("SELECT content FROM properties.departure_packages WHERE id = $1")
            .bind(package_id)
            .fetch_one(&mut *conn)
            .await?;
    let content = encryption.decrypt(
        &format!("properties.departure_package:{package_id}"),
        &sealed,
    )?;
    let packaged: Packaged = serde_json::from_str(&content)
        .map_err(|_| UseCaseError::Internal("a package could not be read".into()))?;
    let parts = packaged.property;
    let parts = parts.authorizations.iter().chain(&parts.rentals);
    let old_ids: Vec<Uuid> = parts.flat_map(ids_of).collect();
    let given = Given {
        package_id,
        workspace_id,
        property_id: Uuid::now_v7(),
        member_id,
        now,
        content,
        new_ids: old_ids.iter().map(|_| Uuid::now_v7()).collect(),
        old_ids,
        old_people: linked.iter().map(|(old, _)| *old).collect(),
        new_people: linked.iter().map(|(_, new)| *new).collect(),
    };

    insert_property(conn, encryption, &given, packaged.registry_number).await?;
    let ended = insert_authorizations(conn, &given, arriving, broker_name).await?;
    let lost = insert_rentals(conn, &given).await?;
    let files = insert_papers(conn, encryption, &given, papers, &lost).await?;
    sqlx::query(
        "INSERT INTO properties.arrivals (workspace_id, property_id, package_id, arrived_at, missing_files, \
         authorization_state, has_rental_without_party) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(workspace_id)
    .bind(given.property_id)
    .bind(package_id)
    .bind(now)
    .bind(&files.missing)
    .bind(ended)
    .bind(!lost.is_empty())
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE properties.departure_packages SET content = NULL, arrived_at = $2, arrived_as = $3 WHERE id = $1",
    )
    .bind(package_id)
    .bind(now)
    .bind(given.property_id)
    .execute(&mut *conn)
    .await?;
    let delivered = erase_files(conn, package_id, &PAPERS).await?;
    end_losses(&mut *conn, package_id, now).await?;

    let actor = Actor::new(Uuid::nil(), workspace_id, Vec::new(), Channel::System);
    let changes = AuditChanges::new()
        .value("arrival", true)
        .value("document_ids", json!(files.document_ids))
        .value("contact_ids", json!(given.new_people));
    let audit = property_arrived(&actor, given.property_id, changes)?;
    outbox::publish(conn, &audit).await?;
    let unused = papers.iter().filter(|file| !files.used.contains(&file.id));
    Ok(ArrivedFiles {
        unused: unused.map(|file| file.new_key.clone()).collect(),
        delivered,
    })
}

/// With a code of the new account. That it has the same registry number or address already does not stop it.
async fn insert_property(
    conn: &mut PgConnection,
    encryption: &Encryption,
    given: &Given,
    registry_number: Option<String>,
) -> Result<(), UseCaseError> {
    let code_number = next_code(&mut *conn, given.workspace_id).await?;
    let number = registry_number.map(RegistryNumber::restore);
    let sealed = number
        .as_ref()
        .map(|number| encryption.encrypt(&context(given.property_id), number.as_str()))
        .transpose()?;
    let hash = number.map(|number| search_hash(encryption, given.workspace_id, &number));
    let own = [
        ("id", "given.property_id"),
        ("workspace_id", "given.workspace_id"),
        ("action_id", "uuidv7()"),
        ("code_number", "$11"),
        ("registered_by_member_id", "given.member_id"),
        ("registry_number", "$12"),
        ("registry_number_hash", "$13"),
        ("version", "1"),
        ("created_at", "given.now"),
        ("updated_at", "given.now"),
    ];
    let from = "given CROSS JOIN LATERAL jsonb_populate_record(NULL::properties.properties, given.content -> 'data') AS r";
    let property = arrives("properties", &own, from);
    given!(sqlx::query(AssertSqlSafe(property)), given)
        .bind(code_number)
        .bind(sealed)
        .bind(hash)
        .execute(&mut *conn)
        .await?;
    // Two of them may be one record there.
    let owners = format!(
        "{GIVEN} INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
         SELECT DISTINCT given.workspace_id, given.property_id, people.new_id, given.member_id, given.now \
         FROM given, named JOIN people ON people.old_id = named.contact_id WHERE named.role = 'owner'"
    );
    given.run(&mut *conn, owners).await?;
    let of_property_and_arrived = [
        ("id", "uuidv7()"),
        ("workspace_id", "given.workspace_id"),
        ("property_id", "given.property_id"),
        ("has_arrived", "true"),
    ];
    let mut history = of_property_and_arrived.to_vec();
    history.push(("sections", "coalesce(r.sections, '{}')"));
    let history = arrives("history", &history, &of_property("history", "history"));
    given.run(&mut *conn, history).await?;
    let prices = of_property("price_changes", "price_changes");
    let prices = arrives("price_changes", &of_property_and_arrived, &prices);
    given.run(&mut *conn, prices).await?;
    let arrived = "INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_at, \
         has_arrived) VALUES (uuidv7(), $1, $2, 'arrived', '{}', $3, true)";
    sqlx::query(arrived)
        .bind(given.workspace_id)
        .bind(given.property_id)
        .bind(given.now)
        .execute(conn)
        .await?;
    Ok(())
}

/// What was in force for the agency ended when the broker left [to confirm by legal]. Answers what happened to the
/// one in force, for the page of the arrival.
async fn insert_authorizations(
    conn: &mut PgConnection,
    given: &Given,
    arriving: &ArrivingProperty,
    broker_name: &str,
) -> Result<Option<&'static str>, UseCaseError> {
    // A restore may lose the property in the account it left, and only the package says when: it is copied in hours.
    let left_on = "(SELECT (coalesce(d.left_at, k.checked_at) AT TIME ZONE 'America/Sao_Paulo')::date \
         FROM properties.departure_packages k LEFT JOIN properties.departure_properties d \
         ON d.workspace_id = k.workspace_id AND d.property_id = k.property_id \
         WHERE k.workspace_id = $11 AND k.property_id = $12)";
    let was_in_force =
        format!("r.ended_on IS NULL AND (r.ends_on IS NULL OR r.ends_on >= {left_on})");
    let is_of_broker = "properties.search_key(r.given_to) = properties.search_key($13)";
    let ended_on = format!(
        "CASE WHEN {was_in_force} AND NOT {is_of_broker} THEN greatest({left_on}, r.starts_on) ELSE r.ended_on END"
    );
    let own = [
        ("id", "part.new_id"),
        ("workspace_id", "given.workspace_id"),
        ("property_id", "given.property_id"),
        ("action_id", "uuidv7()"),
        ("registered_by_member_id", "given.member_id"),
        ("created_at", "given.now"),
        ("ended_on", ended_on.as_str()),
        (
            "anonymized_signers",
            "r.anonymized_signers + (SELECT count(*) FROM lost WHERE lost.role = 'signer' AND lost.of_id = r.id)",
        ),
    ];
    let from = format!(
        "{} JOIN ids AS part ON part.old_id = r.id WHERE EXISTS (SELECT FROM named \
         JOIN people ON people.old_id = named.contact_id WHERE named.role = 'signer' AND named.of_id = r.id)",
        of_property("authorizations", "authorizations")
    );
    let insert = arrives("authorizations", &own, &from);
    given!(sqlx::query(AssertSqlSafe(insert)), given)
        .bind(arriving.workspace_id)
        .bind(arriving.property_id)
        .bind(broker_name)
        .execute(&mut *conn)
        .await?;
    let in_force = format!(
        "{GIVEN} SELECT bool_or({is_of_broker}) FROM {} JOIN ids AS part ON part.old_id = r.id \
         JOIN properties.authorizations a ON a.workspace_id = given.workspace_id AND a.id = part.new_id \
         WHERE {was_in_force}",
        of_property("authorizations", "authorizations")
    );
    let in_force: Option<bool> = given!(sqlx::query_scalar(AssertSqlSafe(in_force)), given)
        .bind(arriving.workspace_id)
        .bind(arriving.property_id)
        .bind(broker_name)
        .fetch_one(&mut *conn)
        .await?;
    let signers = format!(
        "{GIVEN} INSERT INTO properties.authorization_signers (workspace_id, authorization_id, contact_id) \
         SELECT DISTINCT given.workspace_id, part.new_id, people.new_id FROM given, named \
         JOIN people ON people.old_id = named.contact_id JOIN ids AS part ON part.old_id = named.of_id \
         WHERE named.role = 'signer'"
    );
    given.run(&mut *conn, signers).await?;
    let own = [
        ("id", "uuidv7()"),
        ("workspace_id", "given.workspace_id"),
        ("authorization_id", "part.new_id"),
        ("has_arrived", "true"),
        ("fields", "coalesce(r.fields, '{}')"),
    ];
    let from = format!(
        "{} JOIN properties.authorizations a ON a.workspace_id = given.workspace_id AND a.id = part.new_id",
        of_part("authorizations", "authorization_events", "events")
    );
    let events = arrives("authorization_events", &own, &from);
    given.run(conn, events).await?;
    Ok(in_force.map(|is_of_broker| match is_of_broker {
        true => ArrivedAuthorization::GivenToCaptor.as_str(),
        false => ArrivedAuthorization::EndedWithDeparture.as_str(),
    }))
}

/// The new ids of the ones that lost somebody: as in `erase_party`, they arrive without what may speak of them.
async fn insert_rentals(conn: &mut PgConnection, given: &Given) -> Result<Vec<Uuid>, UseCaseError> {
    let has_lost = "(r.anonymized_parties > 0 OR EXISTS (SELECT FROM lost WHERE lost.of_id = r.id \
         OR lost.of_id IN (SELECT (record ->> 'id')::uuid FROM jsonb_array_elements(one.value -> 'records') AS record)))";
    let rentals = format!(
        "{} JOIN ids AS part ON part.old_id = r.id",
        of_property("rentals", "rentals")
    );
    let unless_lost = |column: &str| format!("CASE WHEN NOT {has_lost} THEN r.{column} END");
    let (index, reason) = (
        unless_lost("adjustment_index"),
        unless_lost("ending_reason"),
    );
    let own = [
        ("id", "part.new_id"),
        ("workspace_id", "given.workspace_id"),
        ("property_id", "given.property_id"),
        ("action_id", "uuidv7()"),
        ("registered_by_member_id", "given.member_id"),
        ("created_at", "given.now"),
        ("adjustment_index", index.as_str()),
        ("ending_reason", reason.as_str()),
        (
            "anonymized_parties",
            "r.anonymized_parties + (SELECT count(DISTINCT contact_id) FROM lost WHERE lost.of_id = r.id)",
        ),
    ];
    let insert = arrives("rentals", &own, &rentals);
    given.run(&mut *conn, insert).await?;
    let lost = format!("{GIVEN} SELECT part.new_id FROM {rentals} WHERE {has_lost}");
    let lost: Vec<Uuid> = given!(sqlx::query_scalar(AssertSqlSafe(lost)), given)
        .fetch_all(&mut *conn)
        .await?;
    let parties = format!(
        "{GIVEN} INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role) \
         SELECT DISTINCT given.workspace_id, part.new_id, people.new_id, named.role FROM given, named \
         JOIN people ON people.old_id = named.contact_id JOIN ids AS part ON part.old_id = named.of_id \
         WHERE named.role IN ('landlord', 'tenant', 'guarantor')"
    );
    given.run(&mut *conn, parties).await?;

    let of_rental = [
        ("workspace_id", "given.workspace_id"),
        ("rental_id", "part.new_id"),
    ];
    let new_id = "(SELECT ids.new_id FROM ids WHERE ids.old_id = r.id)";
    // By order of who points to whom.
    type Lists<'a> = [(&'a str, &'a str, &'a [(&'a str, &'a str)]); 7];
    let lists: Lists<'_> = [
        ("rental_adjustments", "adjustments", &[("id", new_id)]),
        (
            "rental_controls",
            "controls",
            &[
                ("turned_on_by_member_id", "given.member_id"),
                ("created_at", "given.now"),
                ("updated_at", "given.now"),
            ],
        ),
        (
            "rental_earlier_amounts",
            "earlier_amounts",
            &[("has_arrived", "true")],
        ),
        (
            "rental_events",
            "events",
            &[
                ("id", "uuidv7()"),
                ("has_arrived", "true"),
                ("fields", "coalesce(r.fields, '{}')"),
                (
                    "adjustment_id",
                    "(SELECT ids.new_id FROM ids WHERE ids.old_id = r.adjustment_id)",
                ),
            ],
        ),
        ("rental_months", "months", &[("created_at", "given.now")]),
        (
            "rental_month_records",
            "records",
            &[
                ("id", new_id),
                ("action_id", "uuidv7()"),
                ("has_arrived", "true"),
                (
                    "contact_id",
                    "(SELECT people.new_id FROM named JOIN people ON people.old_id = named.contact_id \
                     WHERE named.role = 'receiver' AND named.of_id = r.id)",
                ),
            ],
        ),
        (
            "rental_month_events",
            "month_events",
            &[
                ("id", "uuidv7()"),
                ("has_arrived", "true"),
                (
                    "action_id",
                    "CASE WHEN r.new_rent_cents IS NOT NULL THEN uuidv7() END",
                ),
            ],
        ),
    ];
    for (table, list, own) in lists {
        let own = [&of_rental[..], own].concat();
        let insert = arrives(table, &own, &of_part("rentals", table, list));
        given.run(&mut *conn, insert).await?;
    }
    Ok(lost)
}

#[derive(Default)]
struct Papers {
    /// The files of the package that something points to now.
    used: Vec<Uuid>,
    missing: Vec<String>,
    document_ids: Vec<Uuid>,
}

async fn insert_papers(
    conn: &mut PgConnection,
    encryption: &Encryption,
    given: &Given,
    papers: &[ArrivingFile],
    lost: &[Uuid],
) -> Result<Papers, UseCaseError> {
    let mut files = Papers::default();
    for row in packed_files(conn, given.package_id, &PAPERS).await? {
        let details = row.details(encryption)?;
        let copy = papers.iter().find(|copy| copy.id == row.id);
        if row.storage_key.is_some() && copy.is_none() {
            return Err(UseCaseError::Internal(
                "a file of a package was not copied".into(),
            ));
        }
        let new_key = copy.map(|copy| copy.new_key.as_str());
        let part = match row.kind.as_str() {
            "document" if new_key.is_none() => {
                let kind = details.kind.unwrap_or_else(|| row.kind.clone());
                files.missing.push(kind);
                continue;
            }
            "document" => {
                let id = Uuid::now_v7();
                sqlx::query(
                    "INSERT INTO properties.documents (id, workspace_id, property_id, kind, file_name, storage_key, \
                     content_type, size_bytes, sent_by_member_id, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(id)
                .bind(given.workspace_id)
                .bind(given.property_id)
                .bind(details.kind)
                .bind(details.file_name)
                .bind(new_key)
                .bind(details.content_type)
                .bind(row.size_bytes)
                .bind(given.member_id)
                .bind(given.now)
                .execute(&mut *conn)
                .await?;
                files.document_ids.push(id);
                files.used.push(row.id);
                continue;
            }
            "authorization" => row.of_id,
            _ => rental_of(encryption, &row)?,
        };
        let part = given.old_ids.iter().position(|old| *old == part);
        let part = part.map(|index| given.new_ids[index]);
        let part = stored("departure_package_files.of_id", part)?;
        let written = if row.kind == "authorization" {
            sqlx::query(
                "UPDATE properties.authorizations SET file_name = $3, storage_key = $4, content_type = $5, \
                 size_bytes = $6, sent_at = $7::text::timestamptz \
                 WHERE workspace_id = $1 AND id = $2 AND anonymized_signers = 0 AND $4::text IS NOT NULL",
            )
            .bind(given.workspace_id)
            .bind(part)
            .bind(details.file_name)
            .bind(new_key)
            .bind(details.content_type)
            .bind(row.size_bytes)
            .bind(details.sent_at)
            .execute(&mut *conn)
            .await?
        } else {
            sqlx::query(
                "INSERT INTO properties.rental_files (id, workspace_id, rental_id, kind, file_name, storage_key, \
                 content_type, size_bytes, sent_by_member_id, created_at) \
                 SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10 WHERE $6::text IS NOT NULL AND $3 <> ALL ($11)",
            )
            .bind(Uuid::now_v7())
            .bind(given.workspace_id)
            .bind(part)
            .bind(&details.kind)
            .bind(details.file_name)
            .bind(new_key)
            .bind(details.content_type)
            .bind(row.size_bytes)
            .bind(given.member_id)
            .bind(given.now)
            .bind(lost)
            .execute(&mut *conn)
            .await?
        };
        if written.rows_affected() > 0 {
            files.used.push(row.id);
        } else if row.kind != "authorization" || has_arrived(conn, given, part).await? {
            files.missing.push(details.kind.unwrap_or(row.kind));
        }
    }
    Ok(files)
}

/// One that nobody who arrived gave does not arrive, and its file is not missed.
async fn has_arrived(
    conn: &mut PgConnection,
    given: &Given,
    authorization_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM properties.authorizations WHERE workspace_id = $1 AND id = $2)",
    )
    .bind(given.workspace_id)
    .bind(authorization_id)
    .fetch_one(conn)
    .await?)
}

pub(super) fn rental_of(encryption: &Encryption, row: &PackedRow) -> Result<Uuid, UseCaseError> {
    #[derive(Deserialize)]
    struct OfRental {
        rental_id: Uuid,
    }
    let context = format!("properties.departure_package_file:{}", row.id);
    let of: OfRental = opened(encryption, &context, &row.details)?;
    Ok(of.rental_id)
}

async fn erase_files(
    conn: &mut PgConnection,
    package_id: Uuid,
    kinds: &[&str],
) -> Result<Vec<String>, UseCaseError> {
    let keys: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM properties.departure_package_files WHERE package_id = $1 AND kind = ANY ($2) \
         RETURNING storage_key",
    )
    .bind(package_id)
    .bind(kinds)
    .fetch_all(conn)
    .await?;
    Ok(keys.into_iter().flatten().collect())
}

/// The whole package, which will never arrive. Answers the keys to erase.
pub async fn erase_package(
    conn: &mut PgConnection,
    package_id: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    sqlx::query(
        "UPDATE properties.departure_packages SET content = NULL, erased_at = $2 \
         WHERE id = $1 AND content IS NOT NULL",
    )
    .bind(package_id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let mut keys = erase_files(conn, package_id, &PAPERS).await?;
    keys.extend(erase_files(conn, package_id, &PHOTO).await?);
    end_losses(&mut *conn, package_id, now).await?;
    for sql in [
        "DELETE FROM properties.departure_package_people WHERE package_id = $1",
        "DELETE FROM properties.departure_package_rentals WHERE package_id = $1",
    ] {
        sqlx::query(sql)
            .bind(package_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(keys)
}

/// A photo that waits. Its folder is of this attempt, from the copy of its files to the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrivingPhoto {
    pub package_id: Uuid,
    pub workspace_id: Uuid,
    /// The original one.
    pub of_id: Uuid,
    pub file_id: Uuid,
}

struct PackedPhoto {
    photo: Photo,
    versions_bytes: i64,
    files: Vec<ArrivingFile>,
}

/// In the order of the album.
pub async fn list_photos_to_arrive(
    conn: &mut PgConnection,
    encryption: &Encryption,
    package_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    let rows = packed_files(conn, package_id, &["photo"]).await?;
    let mut photos = Vec::new();
    for row in rows {
        photos.push((row.details(encryption)?.position, row.of_id));
    }
    photos.sort_unstable();
    Ok(photos.into_iter().map(|(_, of_id)| of_id).collect())
}

/// None: it is no longer there.
async fn packed_photo(
    conn: &mut PgConnection,
    encryption: &Encryption,
    arriving: ArrivingPhoto,
) -> Result<Option<PackedPhoto>, UseCaseError> {
    let ArrivingPhoto {
        package_id,
        workspace_id,
        of_id,
        file_id,
    } = arriving;
    let property: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT p.id, p.registered_by_member_id FROM properties.arrivals a \
         JOIN properties.properties p ON p.workspace_id = a.workspace_id AND p.id = a.property_id \
         WHERE a.package_id = $1 AND a.workspace_id = $2",
    )
    .bind(package_id)
    .bind(workspace_id)
    .fetch_optional(&mut *conn)
    .await?;
    let mut rows = packed_files(conn, package_id, &PHOTO).await?;
    rows.retain(|row| row.of_id == of_id);
    let original = rows.iter().find(|row| row.width.is_none());
    let (Some((property_id, member_id)), Some(original)) = (property, original) else {
        return Ok(None);
    };
    let details = original.details(encryption)?;
    let mut versions = Vec::new();
    for row in &rows {
        if let Some(width) = row.width {
            versions.push(PhotoVersion {
                width: width.unsigned_abs(),
                height: row.details(encryption)?.height,
            });
        }
    }
    versions.sort_unstable_by_key(|version| version.width);
    let status = details.status.as_deref().and_then(PhotoStatus::parse);
    let photo_type = details.content_type.as_deref().and_then(PhotoType::parse);
    let sha256 = original
        .sha256
        .clone()
        .and_then(|hash| hash.try_into().ok());
    let photo_type = stored("departure_package_files.details", photo_type)?;
    let photo = Photo::restore(PhotoRecord {
        id: Uuid::now_v7(),
        workspace_id,
        owner: PhotoOwner::Property(property_id),
        file_id,
        action_id: Uuid::now_v7(),
        sent_by_member_id: member_id,
        // All of one arrival, so that each stays in its place whatever the order they come in.
        batch_id: property_id,
        batch_place: details.position,
        status: stored("departure_package_files.details", status)?,
        caption: details.caption,
        photo_type,
        sha256: stored("departure_package_files.sha256", sha256)?,
        size_bytes: stored("departure_package_files.size_bytes", original.size_bytes)?,
        versions,
        // No version made with the logo of another account comes: `read_files`.
        logo_version: 0,
        created_at: clock::now(),
    });
    let mut files = Vec::new();
    for row in &rows {
        let version = photo.record().versions.iter();
        let version = version
            .copied()
            .find(|version| row.width.map(i32::unsigned_abs) == Some(version.width));
        files.extend(match version {
            Some(version) => row.arriving(photo.version_key(version), "image/webp"),
            None => row.arriving(photo.original_key(), photo_type.as_str()),
        });
    }
    Ok(Some(PackedPhoto {
        photo,
        versions_bytes: details.versions_bytes,
        files,
    }))
}

enum PhotoRoom {
    Free,
    /// The person already sent the same one.
    Repeated,
}

/// Holds the property and the space until the end of the transaction. None: it was erased, or another run delivered it.
/// No room is an error, and the photo waits.
async fn hold_photo_room(
    conn: &mut PgConnection,
    encryption: &Encryption,
    space: &PhotoSpace,
    arriving: ArrivingPhoto,
) -> Result<Option<(PackedPhoto, PhotoRoom)>, UseCaseError> {
    let Some(packed) = packed_photo(&mut *conn, encryption, arriving).await? else {
        return Ok(None);
    };
    let record = packed.photo.record();
    lock_owner_for_job(&mut *conn, record.workspace_id, record.owner).await?;
    let (waits, count, has_same): (bool, i64, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT FROM properties.departure_package_files WHERE package_id = $3 AND of_id = $4), \
         count(*), coalesce(bool_or(sha256 = $5), false) FROM properties.photos \
         WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.owner.id())
    .bind(arriving.package_id)
    .bind(arriving.of_id)
    .bind(&record.sha256[..])
    .fetch_one(&mut *conn)
    .await?;
    if !waits {
        return Ok(None);
    }
    if has_same {
        return Ok(Some((packed, PhotoRoom::Repeated)));
    }
    if count.unsigned_abs() >= record.owner.kind().max_photos() as u64 {
        return Err(UseCaseError::LimitReached {
            code: "too_many_photos",
            message: "O imóvel já tem todas as fotos que pode ter.".into(),
            retry_after: None,
        });
    }
    hold_space(conn, &packed.photo, space).await?;
    Ok(Some((packed, PhotoRoom::Free)))
}

/// A photo that lost its original or a version, which the operation goes on without: it arrives whole or not at all.
async fn is_photo_lost(
    conn: &mut PgConnection,
    arriving: ArrivingPhoto,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM properties.departure_package_files \
         WHERE package_id = $1 AND kind = ANY ($2) AND of_id = $3 AND storage_key IS NULL)",
    )
    .bind(arriving.package_id)
    .bind(PHOTO)
    .bind(arriving.of_id)
    .fetch_one(conn)
    .await?)
}

/// The files to copy, when there is room for them; the caller ends the transaction before it copies. Empty when the
/// person already sent the same photo, or when it is lost.
pub async fn photo_to_arrive(
    conn: &mut PgConnection,
    encryption: &Encryption,
    space: &PhotoSpace,
    arriving: ArrivingPhoto,
) -> Result<Vec<ArrivingFile>, UseCaseError> {
    if is_photo_lost(&mut *conn, arriving).await? {
        return Ok(Vec::new());
    }
    let held = hold_photo_room(conn, encryption, space, arriving).await?;
    Ok(match held {
        Some((packed, PhotoRoom::Free)) => packed.files,
        _ => Vec::new(),
    })
}

/// Writes the photo, of which the caller copied every file, and takes it out of the package. The page of the arrival
/// counts one that is lost, also when the person had already seen it.
pub async fn arrive_photo(
    conn: &mut PgConnection,
    encryption: &Encryption,
    space: &PhotoSpace,
    arriving: ArrivingPhoto,
    copied: &[ArrivingFile],
    now: OffsetDateTime,
) -> Result<ArrivedFiles, UseCaseError> {
    if is_photo_lost(&mut *conn, arriving).await? {
        let delivered = take_photo(&mut *conn, arriving, now).await?;
        sqlx::query(
            "UPDATE properties.arrivals SET missing_files = missing_files || 'photo'::text, reviewed_at = NULL \
             WHERE package_id = $1 AND workspace_id = $2",
        )
        .bind(arriving.package_id)
        .bind(arriving.workspace_id)
        .execute(conn)
        .await?;
        return Ok(ArrivedFiles {
            unused: copied.iter().map(|file| file.new_key.clone()).collect(),
            delivered,
        });
    }
    let all = || copied.iter().map(|file| file.new_key.clone()).collect();
    let held = hold_photo_room(&mut *conn, encryption, space, arriving).await?;
    let Some((packed, room)) = held else {
        return Ok(ArrivedFiles {
            unused: all(),
            delivered: Vec::new(),
        });
    };
    let unused = match room {
        PhotoRoom::Repeated => all(),
        PhotoRoom::Free if packed.files == copied => {
            insert_photo(&mut *conn, &packed.photo, packed.versions_bytes).await?;
            Vec::new()
        }
        // The same one was there when the files were read, and was removed since then.
        PhotoRoom::Free => return Err(UseCaseError::Conflict("photo".into())),
    };
    let delivered = take_photo(conn, arriving, now).await?;
    Ok(ArrivedFiles { unused, delivered })
}

/// Out of the package. Answers the keys to erase.
async fn take_photo(
    conn: &mut PgConnection,
    arriving: ArrivingPhoto,
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let keys: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM properties.departure_package_files WHERE package_id = $1 AND kind = ANY ($2) AND of_id = $3 \
         RETURNING storage_key",
    )
    .bind(arriving.package_id)
    .bind(PHOTO)
    .bind(arriving.of_id)
    .fetch_all(&mut *conn)
    .await?;
    end_losses(conn, arriving.package_id, now).await?;
    Ok(keys.into_iter().flatten().collect())
}
