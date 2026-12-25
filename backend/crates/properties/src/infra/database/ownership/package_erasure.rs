//! A person leaves the properties on the way to the broker who left (ADR 0004).

use serde_json::json;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::arrival::{erase_package, packed_files, rental_of};

/// A person of the account that a broker left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonOnTheWay {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub contact_id: Uuid,
}

/// The rentals of a person in the properties of a departure that did not arrive, copied or not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct RentalsOnTheWay {
    /// Such a property is not copied yet.
    pub has_one_in_force: bool,
    /// The end of the last one that ended.
    pub ended_on: Option<Date>,
}

/// As in the account they left: in force it also counts for the only owner.
pub async fn rentals_on_the_way(
    conn: &mut PgConnection,
    person: PersonOnTheWay,
) -> Result<RentalsOnTheWay, UseCaseError> {
    // shortcut: who only received a transfer waits for the last rental of the package, because the rental of a
    // transfer is only in the content; keep its rental in departure_package_people if that holds somebody too long.
    Ok(sqlx::query_as(
        "SELECT count(*) FILTER (WHERE ended_on IS NULL) > 0 AS has_one_in_force, max(ended_on) AS ended_on FROM (SELECT t.ended_on FROM properties.departure_package_people q \
         JOIN properties.departure_packages k ON k.id = q.package_id AND k.content IS NOT NULL \
         JOIN properties.departure_package_rentals t ON t.package_id = k.id \
         AND (t.rental_id = q.of_id OR q.role = 'receiver') \
         WHERE q.workspace_id = $1 AND q.contact_id = $3 AND k.departure_id = $2 \
         UNION ALL SELECT r.ended_on FROM properties.departure_properties d \
         JOIN properties.properties p ON p.workspace_id = d.workspace_id AND p.id = d.property_id \
         JOIN properties.rentals r ON r.workspace_id = d.workspace_id AND r.property_id = d.property_id \
         WHERE d.workspace_id = $1 AND d.departure_id = $2 AND p.anonymized_at IS NULL \
         AND NOT EXISTS (SELECT FROM properties.departure_packages k \
         WHERE k.workspace_id = d.workspace_id AND k.property_id = d.property_id) \
         AND (EXISTS (SELECT FROM properties.rental_parties t \
         WHERE t.workspace_id = r.workspace_id AND t.rental_id = r.id AND t.contact_id = $3) \
         OR EXISTS (SELECT FROM properties.rental_month_records m \
         WHERE m.workspace_id = r.workspace_id AND m.rental_id = r.id AND m.contact_id = $3) \
         OR (r.ended_on IS NULL AND EXISTS (SELECT FROM properties.owners o \
         WHERE o.workspace_id = p.workspace_id AND o.property_id = p.id AND o.contact_id = $3) \
         AND NOT EXISTS (SELECT FROM properties.owners o \
         WHERE o.workspace_id = p.workspace_id AND o.property_id = p.id AND o.contact_id <> $3)))) AS rented",
    )
    .bind(person.workspace_id)
    .bind(person.departure_id)
    .bind(person.contact_id)
    .fetch_one(conn)
    .await?)
}

/// Out of every package of this departure that did not arrive, as `erase_owner` does in an account: the property of
/// who owned it alone goes whole, unless `keeps_theirs`. The caller holds the person, as a copy and an arrival do.
/// Answers the keys to erase, in the folder of the departure.
pub async fn erase_from_packages(
    conn: &mut PgConnection,
    encryption: &Encryption,
    person: PersonOnTheWay,
    keeps_theirs: bool,
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let packages: Vec<(Uuid, Vec<u8>)> = sqlx::query_as(
        "SELECT k.id, k.content FROM properties.departure_packages k \
         WHERE k.workspace_id = $1 AND k.departure_id = $2 AND k.content IS NOT NULL \
         AND EXISTS (SELECT FROM properties.departure_package_people q \
         WHERE q.package_id = k.id AND q.contact_id = $3) ORDER BY k.id FOR UPDATE",
    )
    .bind(person.workspace_id)
    .bind(person.departure_id)
    .bind(person.contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut keys = Vec::new();
    for (package_id, sealed) in packages {
        let is_theirs: Option<bool> = sqlx::query_scalar(
            "SELECT bool_and(contact_id = $2) FROM properties.departure_package_people \
             WHERE package_id = $1 AND role = 'owner'",
        )
        .bind(package_id)
        .bind(person.contact_id)
        .fetch_one(&mut *conn)
        .await?;
        keys.extend(match (is_theirs, keeps_theirs) {
            (Some(true), true) => Vec::new(),
            (Some(true), false) => erase_package(conn, package_id, now).await?,
            _ => {
                let context = format!("properties.departure_package:{package_id}");
                let content = encryption.decrypt(&context, &sealed)?;
                take_out(conn, encryption, (package_id, content), person.contact_id).await?
            }
        });
    }
    Ok(keys)
}

/// The numbers are changed by the database, where none of them passes through a float.
const WITHOUT_THEM: &str = "WITH whole AS (SELECT $1::text::jsonb AS content), \
     given AS (SELECT one.line, one.place, (one.line ->> 'id')::uuid AS id FROM whole, \
     jsonb_array_elements(whole.content #> '{property,authorizations}') WITH ORDINALITY AS one (line, place)), \
     rented AS (SELECT one.line, one.place, (one.line ->> 'id')::uuid AS id FROM whole, \
     jsonb_array_elements(whole.content #> '{property,rentals}') WITH ORDINALITY AS one (line, place)), \
     lost AS (SELECT rented.id FROM rented WHERE rented.id = ANY ($4) OR EXISTS (SELECT FROM \
     jsonb_array_elements(rented.line -> 'records') AS one (record) WHERE (one.record ->> 'id')::uuid = ANY ($5))) \
     SELECT jsonb_set(jsonb_set(whole.content, '{property,authorizations}', \
     coalesce((SELECT jsonb_agg(CASE WHEN given.id = ANY ($2) THEN given.line || jsonb_build_object('anonymized_signers', \
     coalesce((given.line ->> 'anonymized_signers')::int, 0) + 1) ELSE given.line END ORDER BY given.place) \
     FROM given WHERE given.id <> ALL ($3)), '[]'::jsonb)), '{property,rentals}', \
     coalesce((SELECT jsonb_agg(CASE WHEN rented.id IN (SELECT id FROM lost) \
     THEN (rented.line - '{adjustment_index,ending_reason}'::text[]) || jsonb_build_object('anonymized_parties', \
     coalesce((rented.line ->> 'anonymized_parties')::int, 0) + (rented.id = ANY ($4))::int) ELSE rented.line END \
     ORDER BY rented.place) FROM rented), '[]'::jsonb))::text, ARRAY(SELECT id FROM lost) FROM whole";

/// The caller holds the package. An authorization that nobody else gave goes, and so do the signed files that name
/// them; what is left is as the copy writes a property that lost somebody.
async fn take_out(
    conn: &mut PgConnection,
    encryption: &Encryption,
    (package_id, content): (Uuid, String),
    contact_id: Uuid,
) -> Result<Vec<String>, UseCaseError> {
    let gone: Vec<(String, Uuid)> = sqlx::query_as(
        "DELETE FROM properties.departure_package_people WHERE package_id = $1 AND contact_id = $2 \
         RETURNING role, of_id",
    )
    .bind(package_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let of = |roles: &[&str]| -> Vec<Uuid> {
        let gone = gone
            .iter()
            .filter(|(role, _)| roles.contains(&role.as_str()));
        gone.map(|(_, of_id)| *of_id).collect()
    };
    let signed = of(&["signer"]);
    let still_given: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT of_id FROM properties.departure_package_people \
         WHERE package_id = $1 AND role = 'signer' AND of_id = ANY ($2)",
    )
    .bind(package_id)
    .bind(&signed)
    .fetch_all(&mut *conn)
    .await?;
    let ended = signed.iter().filter(|id| !still_given.contains(id));
    let ended: Vec<Uuid> = ended.copied().collect();
    let (content, rental_ids): (String, Vec<Uuid>) = sqlx::query_as(WITHOUT_THEM)
        .bind(content)
        .bind(&signed)
        .bind(&ended)
        .bind(of(&["landlord", "tenant", "guarantor"]))
        .bind(of(&["receiver"]))
        .fetch_one(&mut *conn)
        .await?;
    let context = format!("properties.departure_package:{package_id}");
    sqlx::query("UPDATE properties.departure_packages SET content = $2 WHERE id = $1")
        .bind(package_id)
        .bind(encryption.encrypt(&context, &content)?)
        .execute(&mut *conn)
        .await?;

    let mut keys = Vec::new();
    for row in packed_files(conn, package_id, &["authorization", "rental_file"]).await? {
        let line = if row.kind == "authorization" {
            if !signed.contains(&row.of_id) {
                continue;
            }
            json!({})
        } else {
            let rental_id = rental_of(encryption, &row)?;
            if !rental_ids.contains(&rental_id) {
                continue;
            }
            json!({ "rental_id": rental_id, "kind": row.details(encryption)?.kind })
        };
        if row.kind == "authorization" && ended.contains(&row.of_id) {
            sqlx::query("DELETE FROM properties.departure_package_files WHERE id = $1")
                .bind(row.id)
                .execute(&mut *conn)
                .await?;
        } else {
            let context = format!("properties.departure_package_file:{}", row.id);
            sqlx::query(
                "UPDATE properties.departure_package_files SET details = $2, storage_key = NULL, sha256 = NULL, \
                 size_bytes = NULL WHERE id = $1",
            )
            .bind(row.id)
            .bind(encryption.encrypt(&context, &line.to_string())?)
            .execute(&mut *conn)
            .await?;
        }
        keys.extend(row.storage_key);
    }
    Ok(keys)
}

/// The photos that did not arrive yet of properties emptied in the account of the broker, whose rows the caller holds
/// as the arrival of a photo does. Their files go with the cleanup of the packages.
pub(super) async fn forget_waiting_photos(
    conn: &mut PgConnection,
    property_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM properties.departure_package_files f USING properties.departure_packages k \
         WHERE f.package_id = k.id AND k.arrived_as = ANY ($1)",
    )
    .bind(property_ids)
    .execute(conn)
    .await?;
    Ok(())
}

/// Whether erasing the person in the account of the broker also erases files that did not arrive there: of a property
/// they own alone. `left_as`: who they were in the accounts it came from.
pub async fn has_files_on_the_way(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    left_as: &[Uuid],
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM properties.owners o JOIN properties.departure_packages k ON k.arrived_as = o.property_id \
         JOIN properties.departure_package_files f ON f.package_id = k.id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 AND NOT EXISTS (SELECT FROM properties.owners other \
         WHERE other.workspace_id = o.workspace_id AND other.property_id = o.property_id AND other.contact_id <> $2)) \
         OR EXISTS (SELECT FROM properties.departure_packages k \
         JOIN properties.departure_package_files f ON f.package_id = k.id WHERE k.content IS NOT NULL \
         AND k.id IN (SELECT q.package_id FROM properties.departure_package_people q \
         WHERE q.contact_id = ANY ($3) AND q.role = 'owner') \
         AND NOT EXISTS (SELECT FROM properties.departure_package_people other \
         WHERE other.package_id = k.id AND other.role = 'owner' AND other.contact_id <> ALL ($3)))",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(left_as)
    .fetch_one(conn)
    .await?)
}
