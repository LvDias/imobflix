#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::owned_properties::OwnedProperties;
use super::postgres_ownership_repository::TO_REVIEW;
use super::scope::{sees_contact, sees_deal, sees_deal_of};
use super::{contacts, stored};
use crate::application::repositories::traits::{
    DepartureContact, DepartureContactDetail, DepartureDeal, DepartureFile, DepartureRepository,
    DepartureSnapshot, Leaver,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    BlockAtDeparture, DataBlock, DealAtDeparture, DealOfFile, FileAtDeparture, HoldFact, HoldReason,
};
use crate::enterprise::value_objects::{DocumentKind, StageKind};

/// The customers of who leaves: $1 is the workspace, $2 the member.
pub const MINE: &str = "c.workspace_id = $1 AND c.ownership = 'broker' AND c.owner_member_id = $2 \
     AND c.transferred_at IS NULL AND c.merged_into_id IS NULL AND c.anonymized_at IS NULL";

/// The deals `d` a departure looks at. $3 is the user who leaves.
pub fn deals_of_the_departure() -> String {
    format!(
        "d.workspace_id = $1 AND d.transferred_at IS NULL AND (d.id IN ( \
         SELECT p.deal_id FROM customers.deal_parties p JOIN customers.contacts c ON c.id = p.contact_id \
         WHERE p.workspace_id = $1 AND {MINE}) \
         OR d.id IN (SELECT h.deal_id FROM customers.hold_facts h WHERE h.workspace_id = $1 AND h.member_id = $2) \
         OR d.id IN (SELECT a.deal_id FROM customers.deal_assignees a WHERE a.workspace_id = $1 AND a.user_id = $3))"
    )
}

/// Who is in the deal of `deal_id`, and who was taken out of it. $1 is the workspace.
pub fn people_of(deal_id: &str) -> String {
    format!(
        "SELECT p.contact_id FROM customers.deal_parties p WHERE p.workspace_id = $1 AND p.deal_id = {deal_id} \
         UNION ALL SELECT gone.contact_id FROM customers.activities gone WHERE gone.workspace_id = $1 \
         AND gone.deal_id = {deal_id} AND gone.kind = 'party_removed' AND gone.deleted_at IS NULL"
    )
}

/// Of a contact `c`: who left recorded that this customer asked to be erased. It counts with any answer, also
/// a refusal or none.
pub const PASSED_ON: &str = "EXISTS (SELECT FROM customers.broker_requests asked \
     WHERE asked.workspace_id = c.workspace_id AND asked.contact_id = coalesce(c.merged_into_id, c.id) \
     AND asked.kind = 'erasure')";

/// Of a contact `c`: erased because someone asked, and not only by the term of the original. A merged
/// record has the term of the one it became. Who asked the agency after the term counts too, with any answer, like
/// who asked before it.
pub fn erased_on_request() -> String {
    format!(
        "(c.anonymized_at IS NOT NULL AND ({PASSED_ON} OR NOT EXISTS ( \
         SELECT FROM customers.departure_contacts term LEFT JOIN customers.departure_packages waits \
         ON waits.departure_id = term.departure_id AND waits.contact_id = term.contact_id \
         WHERE term.workspace_id = c.workspace_id AND term.contact_id = coalesce(c.merged_into_id, c.id) \
         AND term.original_erased_at IS NOT NULL AND waits.erased_at IS NULL \
         AND NOT EXISTS (SELECT FROM customers.departure_requests later WHERE later.workspace_id = term.workspace_id \
         AND later.departure_id = term.departure_id AND later.contact_id = term.contact_id AND later.kind = 'erasure' \
         AND later.block IS NULL AND later.document_id IS NULL AND later.erasure_request_id IS NULL))))"
    )
}

/// Someone who is or was in the deal of `deal_id` and is not a customer of `member_id`, or was
/// erased, also only from what waits for the broker, or asked the broker for it: the agency may still keep its
/// copy. The preview, the departure and the package ask it, so it cannot look at who already left.
/// It starts from the people: with `c.id IN`, Postgres reads every customer of the account.
pub fn has_someone_left_out(deal_id: &str, member_id: &str) -> String {
    let people = people_of(deal_id);
    let is_erased = erased_on_request();
    format!(
        "EXISTS (SELECT FROM ({people}) AS person JOIN customers.contacts c \
         ON c.workspace_id = $1 AND c.id = person.contact_id \
         WHERE (c.ownership = 'broker' AND c.owner_member_id = {member_id} AND NOT {is_erased} AND NOT {PASSED_ON} \
         AND NOT EXISTS (SELECT FROM customers.departure_packages waits WHERE waits.workspace_id = $1 \
         AND waits.contact_id = coalesce(c.merged_into_id, c.id) AND waits.erased_at IS NOT NULL)) IS NOT TRUE)"
    )
}

pub struct PostgresDepartureRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresDepartureRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DealRow {
    id: Uuid,
    property_title: Option<String>,
    stage: String,
    is_removed: bool,
    closed_on: Option<Date>,
    main_contact_id: Option<Uuid>,
    main_contact_name: Option<String>,
    is_main_mine: bool,
    contact_ids: Vec<Uuid>,
    is_attended: bool,
    is_seen: bool,
}

#[derive(sqlx::FromRow)]
struct FileRow {
    contact_id: Uuid,
    id: Uuid,
    file_name: String,
    kind: String,
    was_sent_by_the_broker: bool,
    names_a_customer_of_the_broker: bool,
    is_in_a_deal: bool,
    is_closed: bool,
    has_someone_left_out: bool,
}

async fn facts_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
) -> Result<HashMap<Uuid, Vec<HoldFact>>, UseCaseError> {
    let rows: Vec<(Uuid, String, OffsetDateTime, Option<OffsetDateTime>, bool)> = sqlx::query_as(
        "SELECT deal_id, reason, recorded_at, ended_at, ended_by_member_id IS NOT DISTINCT FROM $2 \
         FROM customers.hold_facts WHERE workspace_id = $1 AND member_id = $2 ORDER BY recorded_at, id",
    )
    .bind(workspace_id)
    .bind(member_id)
    .fetch_all(conn)
    .await?;
    let mut facts: HashMap<Uuid, Vec<HoldFact>> = HashMap::new();
    for (deal_id, reason, recorded_at, ended_at, was_ended_by_the_broker) in rows {
        let reason = match reason.as_str() {
            "proposal" => Some(HoldReason::Proposal),
            "documentation" => Some(HoldReason::Documentation),
            _ => None,
        };
        facts.entry(deal_id).or_default().push(HoldFact {
            reason: stored("hold_facts.reason", reason)?,
            recorded_at,
            ended_at,
            was_ended_by_the_broker,
        });
    }
    Ok(facts)
}

/// Everything has to be read at one instant: in one snapshot, or with the rows locked.
pub async fn read_snapshot(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    reader: Scope,
    leaver: Leaver,
    text: Option<&str>,
) -> Result<DepartureSnapshot, UseCaseError> {
    let workspace_id = reader.workspace_id();
    let contacts: Vec<(Uuid, String, bool, bool, bool, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT c.id, c.name, ({MINE}) IS TRUE, c.deleted_at IS NOT NULL, \
                 c.assignee_member_id IS NOT NULL AND c.assignee_member_id <> $2, \
                 $3::text IS NULL OR strpos(c.name_key, customers.search_key($3)) > 0 \
                 FROM customers.contacts c WHERE c.workspace_id = $1 AND (({MINE}) \
                 OR (c.assignee_member_id = $2 AND c.transferred_at IS NULL AND c.deleted_at IS NULL)) \
                 ORDER BY c.name_key, c.id"
            )))
            .bind(workspace_id)
            .bind(leaver.member_id)
            .bind(text)
            .fetch_all(&mut *conn)
            .await?;

    let (sees_deal, sees_main) = (sees_deal("d", 4), sees_contact("main", 5));
    let deals = deals_of_the_departure();
    let deals: Vec<DealRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT d.id, d.property_title, s.kind AS stage, d.deleted_at IS NOT NULL AS is_removed, \
             d.closed_on, main.id AS main_contact_id, \
             CASE WHEN {sees_main} THEN main.name END AS main_contact_name, \
             EXISTS (SELECT FROM customers.contacts c WHERE c.id = main.id AND {MINE}) AS is_main_mine, \
             ARRAY(SELECT c.id FROM customers.deal_parties p JOIN customers.contacts c ON c.id = p.contact_id \
             WHERE p.workspace_id = $1 AND p.deal_id = d.id AND {MINE} ORDER BY c.id) AS contact_ids, \
             EXISTS (SELECT FROM customers.deal_assignees a WHERE a.workspace_id = $1 AND a.deal_id = d.id \
             AND a.user_id = $3) AS is_attended, {sees_deal} AS is_seen \
             FROM customers.deals d JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
             LEFT JOIN LATERAL (SELECT c.* FROM customers.deal_parties p \
             JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
             WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id \
             ORDER BY CASE p.role WHEN 'buyer' THEN 0 WHEN 'seller' THEN 1 ELSE 2 END, p.position LIMIT 1) main ON true \
             WHERE {deals} ORDER BY d.created_at, d.id"
        )))
        .bind(workspace_id)
        .bind(leaver.member_id)
        .bind(leaver.user_id)
        .bind(reader.only_user())
        .bind(reader.only_member())
        .fetch_all(&mut *conn)
        .await?;
    let properties = properties
        .list_captured(&mut *conn, workspace_id, leaver.member_id)
        .await?;
    let mut facts = facts_of(conn, workspace_id, leaver.member_id).await?;

    let reviews: (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT count(*), count(older.id) {TO_REVIEW}"
    )))
    .bind(workspace_id)
    .bind(leaver.member_id)
    .fetch_one(&mut *conn)
    .await?;
    let mark: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT md5(concat_ws('|', \
             (SELECT string_agg(c.id || ':' || c.version, ',' ORDER BY c.id) FROM customers.contacts c WHERE {MINE}), \
             (SELECT string_agg(f.contact_id || f.block || f.recorded_at || coalesce(f.replaced_at::text, ''), ',' \
              ORDER BY f.contact_id, f.block) FROM customers.contact_data_facts f JOIN customers.contacts c \
              ON c.id = f.contact_id WHERE f.member_id = $2 AND {MINE}), \
             (SELECT string_agg(t.id::text, ',' ORDER BY t.id) FROM customers.contact_documents t \
              WHERE t.workspace_id = $1 AND t.deleted_at IS NULL AND (t.contact_id IN (SELECT c.id FROM customers.contacts c WHERE {MINE}) \
              OR t.deal_id IN (SELECT p.deal_id FROM customers.deal_parties p JOIN customers.contacts c ON c.id = p.contact_id \
              WHERE p.workspace_id = $1 AND {MINE})))))"
        )))
        .bind(workspace_id)
        .bind(leaver.member_id)
        .fetch_one(&mut *conn)
        .await?;

    let contacts = contacts
        .into_iter()
        .map(
            |(id, name, is_mine, is_removed, has_another_assignee, is_found)| DepartureContact {
                id,
                name,
                is_mine,
                is_removed,
                has_another_assignee,
                is_found,
            },
        )
        .collect();
    let deals = deals
        .into_iter()
        .map(|row| {
            let facts = facts.remove(&row.id).unwrap_or_default();
            let ended_by_others = facts
                .iter()
                .filter(|fact| fact.ended_at.is_some() && !fact.was_ended_by_the_broker)
                .copied()
                .collect();
            Ok(DepartureDeal {
                id: row.id,
                property_title: row.property_title,
                main_contact_id: row.main_contact_id,
                main_contact_name: row.main_contact_name,
                closed_on: row.closed_on,
                contact_ids: row.contact_ids,
                is_attended: row.is_attended,
                is_seen: row.is_seen,
                at_departure: DealAtDeparture {
                    stage: stored("stages.kind", StageKind::parse(&row.stage))?,
                    is_removed: row.is_removed,
                    is_main_customer_of_the_broker: row.is_main_mine,
                    facts,
                },
                ended_by_others,
            })
        })
        .collect::<Result<_, UseCaseError>>()?;
    Ok(DepartureSnapshot {
        contacts,
        deals,
        properties,
        reviews,
        mark,
    })
}

/// Of each customer, the files `reader` can open: theirs, and the ones of their deals without a name.
pub async fn files_of(
    conn: &mut PgConnection,
    reader: Scope,
    leaver: Leaver,
    contact_ids: &[Uuid],
) -> Result<Vec<(Uuid, DepartureFile)>, UseCaseError> {
    let (sees_file, left_out) = (
        sees_deal_of("t", 4),
        has_someone_left_out("one.deal_id", "$2"),
    );
    // Of each deal once: a deal has many files.
    let rows: Vec<FileRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH files AS MATERIALIZED ( \
         SELECT mine.id AS mine_id, t.* FROM unnest($3::uuid[]) AS mine (id) CROSS JOIN LATERAL ( \
         SELECT own.* FROM customers.contact_documents own WHERE own.workspace_id = $1 AND own.contact_id = mine.id \
         AND own.deleted_at IS NULL \
         UNION ALL SELECT shared.* FROM customers.deal_parties p JOIN customers.contact_documents shared \
         ON shared.workspace_id = $1 AND shared.deal_id = p.deal_id AND shared.contact_id IS NULL \
         AND shared.deleted_at IS NULL WHERE p.workspace_id = $1 AND p.contact_id = mine.id) t \
         WHERE {sees_file}), \
         mixed AS MATERIALIZED (SELECT one.deal_id, {left_out} AS has_someone_left_out \
         FROM (SELECT DISTINCT deal_id FROM files WHERE deal_id IS NOT NULL) one) \
         SELECT t.mine_id AS contact_id, t.id, t.file_name, t.kind, \
         t.sender_member_id IS NOT DISTINCT FROM $2 AS was_sent_by_the_broker, \
         t.contact_id IS NOT NULL AS names_a_customer_of_the_broker, t.deal_id IS NOT NULL AS is_in_a_deal, \
         d.closed_on IS NOT NULL AS is_closed, \
         coalesce(mixed.has_someone_left_out, false) AS has_someone_left_out \
         FROM files t LEFT JOIN mixed ON mixed.deal_id = t.deal_id \
         LEFT JOIN customers.deals d ON d.workspace_id = t.workspace_id AND d.id = t.deal_id \
         ORDER BY t.mine_id, t.created_at, t.id"
    )))
    .bind(reader.workspace_id())
    .bind(leaver.member_id)
    .bind(contact_ids)
    .bind(reader.only_user())
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            let file = DepartureFile {
                id: row.id,
                name: row.file_name,
                at_departure: FileAtDeparture {
                    kind: stored("contact_documents.kind", DocumentKind::parse(&row.kind))?,
                    was_sent_by_the_broker: row.was_sent_by_the_broker,
                    names_a_customer_of_the_broker: row.names_a_customer_of_the_broker,
                    deal: row.is_in_a_deal.then_some(DealOfFile {
                        is_closed: row.is_closed,
                        has_someone_left_out: row.has_someone_left_out,
                    }),
                },
            };
            Ok((row.contact_id, file))
        })
        .collect()
}

#[async_trait]
impl DepartureRepository for PostgresDepartureRepository {
    async fn snapshot(
        &self,
        reader: Scope,
        leaver: Leaver,
        text: Option<&str>,
    ) -> Result<DepartureSnapshot, UseCaseError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let snapshot =
            read_snapshot(&mut tx, self.properties.as_ref(), reader, leaver, text).await?;
        tx.commit().await?;
        Ok(snapshot)
    }

    async fn contact(
        &self,
        reader: Scope,
        leaver: Leaver,
        contact_id: Uuid,
    ) -> Result<Option<DepartureContactDetail>, UseCaseError> {
        let workspace_id = reader.workspace_id();
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let is_mine: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT FROM customers.contacts c WHERE c.id = $3 AND c.deleted_at IS NULL AND {MINE})"
        )))
        .bind(workspace_id)
        .bind(leaver.member_id)
        .bind(contact_id)
        .fetch_one(&mut *tx)
        .await?;
        if !is_mine {
            return Ok(None);
        }
        let everything = Scope::everything_in(workspace_id);
        let Some(contact) =
            contacts::find(&mut tx, &self.encryption, everything, contact_id).await?
        else {
            return Ok(None);
        };
        let facts: Vec<(String, Option<OffsetDateTime>, bool)> = sqlx::query_as(
            "SELECT block, replaced_at, kept_value IS NOT NULL FROM customers.contact_data_facts \
             WHERE workspace_id = $1 AND member_id = $2 AND contact_id = $3",
        )
        .bind(workspace_id)
        .bind(leaver.member_id)
        .bind(contact_id)
        .fetch_all(&mut *tx)
        .await?;
        let blocks = DataBlock::ALL
            .into_iter()
            .filter_map(|block| {
                let fact = facts.iter().find(|fact| fact.0 == block.as_str());
                let has_kept_value = fact.is_some_and(|fact| fact.2);
                let has_value = block.value_in(contact.data()).is_some();
                (has_value || has_kept_value).then(|| BlockAtDeparture {
                    block,
                    has_fact: fact.is_some(),
                    replaced_at: fact.and_then(|fact| fact.1),
                    has_kept_value,
                })
            })
            .collect();

        let files = files_of(&mut tx, reader, leaver, &[contact_id]).await?;
        let (left_out, sees_deal) = (
            has_someone_left_out("mine.deal_id", "$2"),
            sees_deal("d", 4),
        );
        let has_mixed_deal: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT FROM customers.deal_parties mine JOIN customers.deals d \
             ON d.workspace_id = mine.workspace_id AND d.id = mine.deal_id \
             WHERE mine.workspace_id = $1 AND mine.contact_id = $3 AND d.deleted_at IS NULL AND {sees_deal} AND {left_out})"
        )))
        .bind(workspace_id)
        .bind(leaver.member_id)
        .bind(contact_id)
        .bind(reader.only_user())
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let files = files.into_iter().map(|(_, file)| file).collect();
        Ok(Some(DepartureContactDetail {
            blocks,
            files,
            has_mixed_deal,
        }))
    }
}
