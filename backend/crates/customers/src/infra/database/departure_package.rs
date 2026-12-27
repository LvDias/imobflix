pub mod arrival;
pub mod referrals;
pub mod request;
pub mod term;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::activities::{self, ActivityRow, PackagedEntry};
use super::contacts::{self, Strength};
use super::postgres_departure_repository::{has_someone_left_out, people_of};
use super::property_searches::{self, SearchColumns};
use super::{data_facts, stored};
use crate::application::repositories::traits::{Departed, FileCopy};
use crate::enterprise::entities::{
    Activity, ActivityContent, DataBlock, EntryAtDeparture, EntryFate, HistoryChange,
};

/// What goes of a customer besides the blocks and the files, which have rows of their own: erasing
/// one of them is a DELETE, and never opens the rest.
#[derive(Serialize, Deserialize)]
pub struct PackagedContact {
    contact_type: String,
    profiles: Vec<String>,
    first_contact_on: Date,
    source: Option<String>,
    labels: Vec<PackagedLabel>,
    history: Vec<PackagedEntry>,
    follow_ups: Vec<PackagedFollowUp>,
    leads: Vec<PackagedLead>,
    closed_deals: Vec<PackagedClosedDeal>,
    /// The ones they are in that go, each in a row of its own.
    deal_ids: Vec<Uuid>,
    /// Missing in a package made before it existed.
    #[serde(default)]
    property_search: Option<SearchColumns>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedLabel {
    name: String,
    color: String,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedFollowUp {
    deal_id: Option<Uuid>,
    /// The one it was about, also when that deal stays in the agency.
    of_deal_id: Option<Uuid>,
    action: String,
    due_on: Date,
    due_time: Option<Time>,
    completed_at: Option<OffsetDateTime>,
    /// Missing in a package made before visits existed.
    #[serde(default)]
    is_visit: bool,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedLead {
    deal_id: Uuid,
    intent: String,
    property_of_interest: Option<String>,
    down_payment_cents: Option<i64>,
    desired_installment_cents: Option<i64>,
    received_at: OffsetDateTime,
}

/// All the broker keeps of a deal that stays in the agency, and only of one they could open.
#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedClosedDeal {
    property_title: Option<String>,
    closed_on: Date,
}

/// Written once for each departure: two customers of one deal may arrive at different moments.
#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedDeal {
    property_title: Option<String>,
    development: Option<String>,
    floor_plan: Option<String>,
    property_use: Option<String>,
    property_type: Option<String>,
    value_cents: Option<i64>,
    due_on: Option<Date>,
    stage_name: String,
    stage_kind: String,
    /// Absent in a package from before it, which is of the sales.
    #[serde(default)]
    funnel: Option<String>,
    /// Absent in a package from before it.
    #[serde(default)]
    simple_stage_since: Option<OffsetDateTime>,
    loss_reason: Option<String>,
    /// Absent in a package from before it. Goes only with the reason.
    #[serde(default)]
    lost_on: Option<Date>,
    #[sqlx(skip)]
    labels: Vec<PackagedLabel>,
    #[sqlx(skip)]
    parties: Vec<PackagedParty>,
    #[sqlx(skip)]
    history: Vec<PackagedEntry>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedParty {
    contact_id: Uuid,
    role: String,
}

#[derive(Serialize, Deserialize)]
struct PackagedFile {
    file_name: String,
    kind: String,
    content_type: String,
    size_bytes: i64,
    created_at: OffsetDateTime,
    /// None: it arrives in the customer.
    deal_id: Option<Uuid>,
    names_the_customer: bool,
    /// Of a deal with someone who did not come.
    may_name_others: bool,
}

#[derive(sqlx::FromRow)]
pub struct FileRow {
    pub id: Uuid,
    pub storage_key: String,
    pub content_type: String,
    file_name: String,
    kind: String,
    size_bytes: i64,
    created_at: OffsetDateTime,
    deal_id: Option<Uuid>,
    names_the_customer: bool,
    may_name_others: bool,
}

fn sealed(
    encryption: &Encryption,
    context: &str,
    content: &impl Serialize,
) -> Result<Vec<u8>, UseCaseError> {
    let text = serde_json::to_string(content)
        .map_err(|_| UseCaseError::Internal("a package could not be written".into()))?;
    encryption.encrypt(context, &text)
}

/// Of the departure in $2.
const MEMBER: &str =
    "(SELECT member_id FROM customers.departures WHERE workspace_id = $1 AND id = $2)";

/// The files that go with this customer. One without a customer named is in the list of everyone of
/// the deal, and goes with the first, while nobody of the deal is left out or was erased. The lock
/// makes an erasure of one of them wait, or be seen.
pub async fn files_of(
    conn: &mut PgConnection,
    departed: Departed,
) -> Result<Vec<FileRow>, UseCaseError> {
    let left_out = has_someone_left_out("t.deal_id", MEMBER);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.id, t.storage_key, t.content_type, t.file_name, t.kind, t.size_bytes, t.created_at, \
         CASE WHEN EXISTS (SELECT FROM customers.departure_deals d WHERE d.departure_id = $2 \
         AND d.deal_id = t.deal_id AND d.status = 'left') THEN t.deal_id END AS deal_id, \
         t.contact_id IS NOT NULL AS names_the_customer, {left_out} AS may_name_others \
         FROM customers.departure_files l JOIN customers.contact_documents t \
         ON t.workspace_id = l.workspace_id AND t.id = l.document_id \
         WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.contact_id = $3 AND t.deleted_at IS NULL \
         AND (t.contact_id IS NOT NULL OR NOT ({left_out} OR EXISTS (SELECT FROM customers.departure_package_files other \
         JOIN customers.departure_packages p ON p.id = other.package_id \
         WHERE p.departure_id = $2 AND other.document_id = t.id))) \
         ORDER BY t.id FOR SHARE OF t"
    )))
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_all(conn)
    .await?)
}

/// An erasure holds its customer too: it comes before this, or finds the package written. The ones of
/// the same deals count, because a file without a name may be about any of them.
async fn hold_people(conn: &mut PgConnection, departed: Departed) -> Result<(), UseCaseError> {
    let people = people_of("mine.deal_id");
    let people: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT $2 UNION SELECT person.contact_id FROM customers.deal_parties mine \
         CROSS JOIN LATERAL ({people}) AS person \
         WHERE mine.workspace_id = $1 AND mine.contact_id = $2"
    )))
    .bind(departed.workspace_id)
    .bind(departed.contact_id)
    .fetch_all(&mut *conn)
    .await?;
    contacts::hold_with_merged(conn, departed.workspace_id, &people, Strength::NoKeyUpdate).await
}

/// The content of a deal goes when nobody else of it is on the way: they arrived or were erased. Who
/// is still held in the agency counts as on the way.
pub async fn finish_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    let is_over = "d.workspace_id = $1 AND d.deal_id IN (SELECT mine.deal_id FROM customers.deal_parties mine \
         WHERE mine.workspace_id = $1 AND mine.contact_id = $2) AND NOT EXISTS ( \
         SELECT FROM customers.departure_contacts l \
         JOIN customers.deal_parties p ON p.workspace_id = l.workspace_id AND p.contact_id = l.contact_id \
         JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
         LEFT JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
         WHERE l.departure_id = d.departure_id AND p.deal_id = d.deal_id \
         AND (k.content IS NOT NULL OR (k.id IS NULL AND c.anonymized_at IS NULL)))";
    for sql in [
        format!(
            "DELETE FROM customers.departure_package_deals d WHERE d.arrived_as IS NULL AND {is_over}"
        ),
        format!(
            "UPDATE customers.departure_package_deals d SET content = NULL \
             WHERE d.content IS NOT NULL AND d.arrived_as IS NOT NULL AND {is_over}"
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(contact_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// False when there is nothing to write: it was erased, or another run wrote it.
pub async fn insert(
    conn: &mut PgConnection,
    encryption: &Encryption,
    departed: Departed,
    copies: &[FileCopy],
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let Departed {
        workspace_id,
        departure_id,
        contact_id,
    } = departed;
    hold_people(conn, departed).await?;
    let found = contacts::find_who_left(conn, encryption, workspace_id, contact_id).await?;
    let Some(contact) = found else {
        return Ok(false);
    };
    let broker: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM customers.departures WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .fetch_one(&mut *conn)
    .await?;
    let listed: HashSet<Uuid> = sqlx::query_scalar(
        "SELECT contact_id FROM customers.departure_contacts WHERE workspace_id = $1 AND departure_id = $2",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();

    let deal_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT l.deal_id FROM customers.departure_deals l JOIN customers.deal_parties p \
         ON p.workspace_id = l.workspace_id AND p.deal_id = l.deal_id \
         WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.status = 'left' AND p.contact_id = $3 \
         ORDER BY l.deal_id",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;

    let data = contact.data();
    let content = PackagedContact {
        contact_type: data.contact_type.as_str().into(),
        profiles: data
            .profiles
            .iter()
            .map(|profile| profile.as_str().into())
            .collect(),
        first_contact_on: data.first_contact_on,
        source: data.source.map(|source| source.as_str().into()),
        labels: sqlx::query_as(
            "SELECT l.name, l.color FROM customers.contact_labels c JOIN customers.labels l \
             ON l.workspace_id = c.workspace_id AND l.id = c.label_id \
             WHERE c.workspace_id = $1 AND c.contact_id = $2 AND l.deleted_at IS NULL ORDER BY l.name_key",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_all(&mut *conn)
        .await?,
        history: history(conn, departed, None, broker, false, &listed).await?,
        // The text may name who is left out of the deal.
        follow_ups: sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT d.deal_id, f.deal_id AS of_deal_id, f.action, f.due_on, f.due_time, f.completed_at, \
             f.is_visit, f.note \
             FROM customers.departure_follow_ups l JOIN customers.follow_ups f \
             ON f.workspace_id = l.workspace_id AND f.id = l.follow_up_id \
             LEFT JOIN customers.departure_deals d ON d.departure_id = l.departure_id \
             AND d.deal_id = f.deal_id AND d.status = 'left' \
             WHERE l.workspace_id = $1 AND l.departure_id = $2 AND f.contact_id = $3 AND f.deleted_at IS NULL \
             AND NOT {} ORDER BY f.due_on, f.id",
            has_someone_left_out("f.deal_id", MEMBER)
        )))
        .bind(workspace_id)
        .bind(departure_id)
        .bind(contact_id)
        .fetch_all(&mut *conn)
        .await?,
        leads: sqlx::query_as(
            "SELECT l.deal_id, l.intent, l.property_of_interest, l.down_payment_cents, \
             l.desired_installment_cents, l.received_at FROM customers.leads l \
             JOIN customers.departure_deals d ON d.workspace_id = l.workspace_id AND d.deal_id = l.deal_id \
             WHERE l.workspace_id = $1 AND d.departure_id = $2 AND d.status = 'left' AND l.contact_id = $3 \
             AND l.deleted_at IS NULL ORDER BY l.received_at, l.id",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(contact_id)
        .fetch_all(&mut *conn)
        .await?,
        closed_deals: sqlx::query_as(
            "SELECT d.property_title, d.closed_on FROM customers.departure_deals l \
             JOIN customers.deals d ON d.workspace_id = l.workspace_id AND d.id = l.deal_id \
             JOIN customers.deal_parties p ON p.workspace_id = d.workspace_id AND p.deal_id = d.id \
             WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.status = 'closed' AND l.was_seen \
             AND p.contact_id = $3 AND d.closed_on IS NOT NULL ORDER BY d.closed_on, d.id",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(contact_id)
        .fetch_all(&mut *conn)
        .await?,
        deal_ids,
        property_search: property_searches::written_only_by(conn, workspace_id, contact_id, broker)
            .await?,
    };

    let package_id = Uuid::now_v7();
    let context = format!("customers.departure_package:{package_id}");
    let written = sqlx::query(
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (departure_id, contact_id) DO NOTHING",
    )
    .bind(package_id)
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_id)
    .bind(sealed(encryption, &context, &content)?)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    if written.rows_affected() == 0 {
        return Ok(false);
    }

    let blocks: Vec<(String, Option<Date>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT block, changed_on, value FROM customers.departure_fields \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3 ORDER BY block",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let (mut names, mut days, mut values) = (Vec::new(), Vec::new(), Vec::new());
    for (block, changed_on, kept_value) in blocks {
        let block = stored("departure_fields.block", DataBlock::parse(&block))?;
        let value = match kept_value {
            Some(value) => Some(data_facts::decrypted(
                encryption, contact_id, block, &value,
            )?),
            None => block.value_in(data),
        };
        let Some(value) = value else { continue };
        let context = format!(
            "customers.departure_package:{package_id}:{}",
            block.as_str()
        );
        names.push(block.as_str());
        days.push(changed_on);
        values.push(sealed(encryption, &context, &value)?);
    }
    sqlx::query(
        "INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, changed_on, value) \
         SELECT $1, $2, * FROM unnest($3::text[], $4::date[], $5::bytea[])",
    )
    .bind(workspace_id)
    .bind(package_id)
    .bind(names)
    .bind(days)
    .bind(values)
    .execute(&mut *conn)
    .await?;

    for file in files_of(conn, departed).await? {
        let copy = copies
            .iter()
            .find(|copy| copy.document_id == file.id)
            .ok_or_else(|| UseCaseError::Conflict("departure file".into()))?;
        let details = PackagedFile {
            file_name: file.file_name,
            kind: file.kind,
            content_type: file.content_type,
            size_bytes: file.size_bytes,
            created_at: file.created_at,
            deal_id: file.deal_id,
            names_the_customer: file.names_the_customer,
            may_name_others: file.may_name_others,
        };
        let context = format!("customers.departure_package_file:{}", copy.id);
        sqlx::query(
            "INSERT INTO customers.departure_package_files (id, workspace_id, package_id, document_id, \
             details, storage_key, sha256) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(copy.id)
        .bind(workspace_id)
        .bind(package_id)
        .bind(file.id)
        .bind(sealed(encryption, &context, &details)?)
        .bind(copy.stored.as_ref().map(|stored| &stored.storage_key))
        .bind(copy.stored.as_ref().map(|stored| &stored.sha256))
        .execute(&mut *conn)
        .await?;
    }

    for deal_id in content.deal_ids {
        let deal = deal(conn, departed, deal_id, broker, &listed).await?;
        let context = format!("customers.departure_package_deal:{departure_id}:{deal_id}");
        sqlx::query(
            "INSERT INTO customers.departure_package_deals (workspace_id, departure_id, deal_id, content) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (departure_id, deal_id) DO UPDATE SET content = EXCLUDED.content \
             WHERE departure_package_deals.content IS NULL",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(deal_id)
        .bind(sealed(encryption, &context, &deal)?)
        .execute(&mut *conn)
        .await?;
    }
    Ok(true)
}

async fn deal(
    conn: &mut PgConnection,
    departed: Departed,
    deal_id: Uuid,
    broker: Uuid,
    listed: &HashSet<Uuid>,
) -> Result<PackagedDeal, UseCaseError> {
    let mut deal: PackagedDeal = sqlx::query_as(
        "SELECT d.property_title, d.development, d.floor_plan, d.property_use, d.property_type, d.value_cents, \
         d.due_on, s.name AS stage_name, s.kind AS stage_kind, s.funnel, d.simple_stage_since, \
         d.loss_reason, d.lost_on FROM customers.deals d \
         JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
         WHERE d.workspace_id = $1 AND d.id = $2",
    )
    .bind(departed.workspace_id)
    .bind(deal_id)
    .fetch_one(&mut *conn)
    .await?;
    let parties: Vec<PackagedParty> = sqlx::query_as(
        "SELECT contact_id, role FROM customers.deal_parties \
         WHERE workspace_id = $1 AND deal_id = $2 ORDER BY position",
    )
    .bind(departed.workspace_id)
    .bind(deal_id)
    .fetch_all(&mut *conn)
    .await?;
    deal.parties = parties
        .into_iter()
        .filter(|party| listed.contains(&party.contact_id))
        .collect();
    let is_mixed: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {}",
        has_someone_left_out("$3", MEMBER)
    )))
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(deal_id)
    .fetch_one(&mut *conn)
    .await?;
    deal.labels = sqlx::query_as(
        "SELECT l.name, l.color FROM customers.deal_labels c JOIN customers.labels l \
         ON l.workspace_id = c.workspace_id AND l.id = c.label_id \
         WHERE c.workspace_id = $1 AND c.deal_id = $2 AND l.deleted_at IS NULL ORDER BY l.name_key",
    )
    .bind(departed.workspace_id)
    .bind(deal_id)
    .fetch_all(&mut *conn)
    .await?;
    deal.history = history(conn, departed, Some(deal_id), broker, is_mixed, listed).await?;
    // Of the last time it was marked as lost. When nobody can say who did it, it stays.
    let last_loss = deal.history.iter().rev().find(|entry| entry.is_loss());
    if !last_loss.is_some_and(PackagedEntry::has_details) {
        deal.loss_reason = None;
        deal.lost_on = None;
    }
    Ok(deal)
}

/// Of one deal or, without it, of the customer alone.
async fn history(
    conn: &mut PgConnection,
    departed: Departed,
    deal_id: Option<Uuid>,
    broker: Uuid,
    has_someone_left_out: bool,
    listed: &HashSet<Uuid>,
) -> Result<Vec<PackagedEntry>, UseCaseError> {
    let rows: Vec<ActivityRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM customers.activities WHERE workspace_id = $1 AND deleted_at IS NULL \
         AND (deal_id = $3 OR ($3 IS NULL AND deal_id IS NULL AND contact_id = $2)) ORDER BY occurred_at, id",
        activities::COLUMNS
    )))
    .bind(departed.workspace_id)
    .bind(departed.contact_id)
    .bind(deal_id)
    .fetch_all(conn)
    .await?;
    let activities = rows
        .into_iter()
        .map(Activity::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    let own_proposals: HashSet<Uuid> = activities
        .iter()
        .filter(|activity| {
            activity.proposal().is_some() && activity.data().author_id == Some(broker)
        })
        .map(Activity::id)
        .collect();
    let mut entries = Vec::new();
    for activity in &activities {
        let data = activity.data();
        let at_departure = EntryAtDeparture {
            was_written_by_the_broker: data.author_id == Some(broker),
            has_someone_left_out,
            answers_own_proposal: matches!(
                data.content,
                ActivityContent::History {
                    change: HistoryChange::ProposalAnswered { proposal_id: Some(id), .. },
                    ..
                } if own_proposals.contains(&id)
            ),
        };
        let fate = at_departure.fate(&data.content, |id| listed.contains(&id));
        if fate != EntryFate::Stays {
            let by_the_broker = at_departure.was_written_by_the_broker;
            entries.push(PackagedEntry::new(data, fate, by_the_broker));
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;

    use super::super::erasure::{Cause, Reach, erase, erase_contact};
    use super::super::{PostgresOriginalTermRepository, PostgresPrivacyRepository};
    use super::*;
    use crate::application::audit::contact_anonymized;
    use crate::application::repositories::traits::{
        AnonymizeResult, Arriving, CustomerRequestAnswer, Erased, OriginalTermRepository,
        PrivacyRepository, ShownToErase,
    };
    use crate::application::scope::Scope;
    use crate::enterprise::entities::{Contact, Deal};
    use crate::test_support::{
        actor, encryption, holds_by_id, insert_contact, insert_deal, no_properties,
    };

    struct Left {
        workspace_id: Uuid,
        departure_id: Uuid,
        broker: Uuid,
        ana: Contact,
        bia: Contact,
        deal: Deal,
        document_id: Uuid,
    }

    /// Ana and Bia left with their deal, which has a file that names nobody and a note.
    async fn left(pool: &PgPool) -> Left {
        let [workspace_id, departure_id, member_id, broker, document_id] =
            std::array::from_fn(|_| Uuid::now_v7());
        let ana = insert_contact(pool, workspace_id, "Ana Inventada").await;
        let bia = insert_contact(pool, workspace_id, "Bia Inventada").await;
        let deal = insert_deal(pool, &[&ana, &bia]).await;
        for sql in [
            "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
             SELECT $2, $1, $3, $4, $3, now() WHERE $5 <> $6",
            "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $3, transferred_at = now() \
             WHERE workspace_id = $1 AND num_nonnulls($2, $4, $5, $6) = 4",
            "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
             SELECT $1, $2, id, now() FROM customers.contacts WHERE workspace_id = $1 AND num_nonnulls($3, $4, $5, $6) = 4",
            "INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, \
             held_by_proposal, held_by_documentation) \
             SELECT $1, $2, $5, 'left', true, false, false WHERE num_nonnulls($3, $4, $6) = 3",
            "INSERT INTO customers.contact_documents (id, workspace_id, deal_id, kind, file_name, storage_key, \
             content_type, size_bytes, sender_member_id, created_at, updated_at) \
             SELECT $6, $1, $5, 'other', 'rg.pdf', 'contact-documents/' || $6, 'application/pdf', 2, $3, now(), now() \
             WHERE num_nonnulls($2, $4) = 2",
            "INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id) \
             SELECT $1, $2, id, $6 FROM customers.contacts WHERE workspace_id = $1 AND num_nonnulls($3, $4, $5) = 3",
            "INSERT INTO customers.departure_fields (workspace_id, departure_id, contact_id, block) \
             SELECT $1, $2, id, block FROM customers.contacts, unnest(ARRAY['name', 'whatsapp', 'document']) block \
             WHERE workspace_id = $1 AND num_nonnulls($3, $4, $5, $6) = 4",
            "INSERT INTO customers.activities (id, workspace_id, deal_id, author_id, kind, body, occurred_at, \
             created_at, updated_at) SELECT $2, $1, $5, $4, 'note', 'Nota do corretor', now(), now(), now() \
             WHERE num_nonnulls($3, $6) = 2",
        ] {
            sqlx::query(sql)
                .bind(workspace_id)
                .bind(departure_id)
                .bind(member_id)
                .bind(broker)
                .bind(deal.id())
                .bind(document_id)
                .execute(pool)
                .await
                .unwrap();
        }
        Left {
            workspace_id,
            departure_id,
            broker,
            ana,
            bia,
            deal,
            document_id,
        }
    }

    impl Left {
        fn of(&self, contact: &Contact) -> Departed {
            Departed {
                workspace_id: self.workspace_id,
                departure_id: self.departure_id,
                contact_id: contact.id(),
            }
        }

        async fn copy(&self, pool: &PgPool, contact: &Contact) {
            let copies = [FileCopy {
                id: Uuid::now_v7(),
                document_id: self.document_id,
                stored: None,
            }];
            let mut tx = pool.begin().await.unwrap();
            let departed = self.of(contact);
            let is_written = insert(&mut tx, &encryption(), departed, &copies, clock::now()).await;
            assert!(is_written.unwrap());
            tx.commit().await.unwrap();
        }

        /// How many files go with Bia, and whether the note of the deal goes with its text.
        async fn goes_with_bia(&self, pool: &PgPool) -> (usize, bool) {
            let mut conn = pool.acquire().await.unwrap();
            let files = files_of(&mut conn, self.of(&self.bia)).await.unwrap();
            let listed = [&self.ana, &self.bia].map(Contact::id).into();
            let of_bia = self.of(&self.bia);
            let deal = deal(&mut conn, of_bia, self.deal.id(), self.broker, &listed);
            let deal = serde_json::to_string(&deal.await.unwrap()).unwrap();
            (files.len(), deal.contains("Nota do corretor"))
        }

        /// Another record of Ana, taken out of the deal, was merged into hers, and she is no longer in it.
        async fn repeats_ana(&self, pool: &PgPool) -> Uuid {
            let merged = insert_contact(pool, self.workspace_id, "Ana Repetida").await;
            for sql in [
                "UPDATE customers.contacts old SET merged_into_id = kept.id, deleted_at = now(), \
                 ownership = kept.ownership, owner_member_id = kept.owner_member_id \
                 FROM customers.contacts kept WHERE kept.id = $1 AND old.id = $2",
                "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, \
                 occurred_at, created_at, updated_at) SELECT gen_random_uuid(), workspace_id, deal_id, $2, \
                 'party_removed', '{\"role\":{\"role\":\"buyer\"}}', now(), now(), now() \
                 FROM customers.deal_parties WHERE contact_id = $1",
                "DELETE FROM customers.deal_parties WHERE contact_id = $1 AND contact_id <> $2",
            ] {
                let sql = sqlx::query(sql).bind(self.ana.id()).bind(merged.id());
                assert_eq!(sql.execute(pool).await.unwrap().rows_affected(), 1);
            }
            merged.id()
        }

        /// In the individual account `own_id`, not committed yet.
        async fn arrive(&self, conn: &mut PgConnection, contact: &Contact, own_id: Uuid) {
            let package_id = sqlx::query_scalar(
                "SELECT id FROM customers.departure_packages WHERE contact_id = $1",
            )
            .bind(contact.id())
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            let arriving = Arriving {
                package_id,
                departed: self.of(contact),
                user_id: self.broker,
            };
            let (encryption, now) = (encryption(), clock::now());
            let arrived = arrival::insert(conn, &encryption, arriving, own_id, &[], now);
            arrived.await.unwrap();
        }

        /// The file without a name went with the first one copied: here it is still to go with Bia.
        async fn forgets_the_files(&self, pool: &PgPool) {
            sqlx::query("DELETE FROM customers.departure_package_files")
                .execute(pool)
                .await
                .unwrap();
        }

        /// Both copied, and what may be of either of them only with Bia: a follow-up of the deal and the file
        /// without a name.
        async fn copy_with_the_rest_in_bia(&self, pool: &PgPool) {
            sqlx::query(
                "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, \
                 due_on, created_at, updated_at) SELECT gen_random_uuid(), $1, $2, deal_id, $4, action, now()::date, now(), now() \
                 FROM (VALUES ($3, 'Do negócio'), (NULL, 'Da Bia')) one (deal_id, action)",
            )
            .bind(self.workspace_id)
            .bind(self.bia.id())
            .bind(self.deal.id())
            .bind(self.broker)
            .execute(pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO customers.departure_follow_ups (workspace_id, departure_id, follow_up_id) \
                 SELECT $1, $2, id FROM customers.follow_ups WHERE workspace_id = $1",
            )
            .bind(self.workspace_id)
            .bind(self.departure_id)
            .execute(pool)
            .await
            .unwrap();
            self.copy(pool, &self.ana).await;
            self.forgets_the_files(pool).await;
            self.copy(pool, &self.bia).await;
        }

        /// What arrived in the individual account `own_id`: the follow-ups and how many files were missing.
        async fn arrived_in(&self, pool: &PgPool, own_id: Uuid) -> (Vec<String>, i64) {
            sqlx::query_as(
                "SELECT (SELECT array_agg(action ORDER BY action) FROM customers.follow_ups WHERE workspace_id = $1), \
                 (SELECT sum(cardinality(missing_files)) FROM customers.arrivals WHERE workspace_id = $1)",
            )
            .bind(own_id)
            .fetch_one(pool)
            .await
            .unwrap()
        }

        async fn copied(&self, pool: &PgPool) -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM customers.departure_package_files")
                .fetch_one(pool)
                .await
                .unwrap()
        }
    }

    async fn commit_when_awaited(pool: &PgPool, writing: sqlx::Transaction<'_, sqlx::Postgres>) {
        for _ in 0..1_000 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity \
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting == 1 {
                writing.commit().await.unwrap();
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("nobody waited for the other transaction");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_merged_records_of_who_goes_are_held_too_by_id(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        let ids = [Uuid::from_u128(1), left.ana.id(), left.bia.id()];
        let gone = insert_contact(&pool, left.ana.workspace_id(), "Ana Inventada").await;
        let merge = "UPDATE customers.contacts SET id = $2, merged_into_id = $3, deleted_at = now() WHERE id = $1";
        sqlx::query(merge)
            .bind(gone.id())
            .bind(ids[0])
            .bind(ids[1])
            .execute(&pool)
            .await
            .unwrap();
        let hold = async {
            let mut tx = pool.begin().await.unwrap();
            request::hold(&mut tx, left.of(&left.ana)).await
        };
        assert!(!holds_by_id(&pool, &ids, hold).await.unwrap());
    }

    /// Ana asked the agency, and the broker contested or did not answer yet.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_copy_of_the_agency_goes_and_the_package_of_who_asked_stays_whole(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        let of_ana = left.of(&left.ana);
        let by = (Uuid::now_v7(), Uuid::now_v7());
        let erase = async || {
            let mut tx = pool.begin().await.unwrap();
            assert!(!request::hold(&mut tx, of_ana).await.unwrap());
            let gone =
                request::erase_copy(&mut tx, &*no_properties(), of_ana, by, clock::now()).await;
            tx.commit().await.unwrap();
            gone.unwrap()
        };
        assert!(matches!(erase().await, request::Taken::Kept));
        assert_eq!(
            left.goes_with_bia(&pool).await,
            (1, true),
            "Ana was not copied yet"
        );

        left.copy(&pool, &left.ana).await;
        let kept = "SELECT (SELECT count(*) FROM customers.departure_packages WHERE content IS NOT NULL), \
             (SELECT count(*) FROM customers.departure_package_files), \
             (SELECT count(*) FROM customers.departure_package_deals WHERE content IS NOT NULL)";
        let kept =
            async || -> (i64, i64, i64) { sqlx::query_as(kept).fetch_one(&pool).await.unwrap() };
        let before = kept().await;
        assert_eq!((before.0, before.1), (1, 1));
        erase().await;
        assert_eq!(kept().await, before);
        assert_eq!(left.goes_with_bia(&pool).await, (0, false));

        let mut tx = pool.begin().await.unwrap();
        request::hold(&mut tx, of_ana).await.unwrap();
        request::erase_what_waits(
            &mut tx,
            no_properties().as_ref(),
            of_ana,
            CustomerRequestAnswer::Done,
            clock::now(),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let after = kept().await;
        assert_eq!((after.0, after.1), (0, 0));
    }

    /// The agency keeps its copy of Ana for 5 years, and Bia is copied after the package of Ana was erased.
    #[sqlx::test(migrations = "./migrations")]
    async fn nothing_that_may_be_of_who_was_erased_goes_with_another_customer(pool: PgPool) {
        let left = left(&pool).await;
        left.copy(&pool, &left.ana).await;
        sqlx::query("DELETE FROM customers.departure_package_files")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(left.goes_with_bia(&pool).await, (1, true));

        let mut tx = pool.begin().await.unwrap();
        request::hold(&mut tx, left.of(&left.ana)).await.unwrap();
        request::erase_what_waits(
            &mut tx,
            no_properties().as_ref(),
            left.of(&left.ana),
            CustomerRequestAnswer::Done,
            clock::now(),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(left.goes_with_bia(&pool).await, (0, false));
        let kept: bool =
            sqlx::query_scalar("SELECT bool_and(anonymized_at IS NULL) FROM customers.contacts")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(kept);
    }

    /// Ana leaves the agency by the term, alone or in a record merged into hers, and Bia is copied later.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_term_of_the_original_takes_nothing_from_another_customer(pool: PgPool) {
        for was_merged in [false, true] {
            let left = left(&pool).await;
            let ana = left.ana.id();
            left.copy(&pool, &left.ana).await;
            sqlx::query("DELETE FROM customers.departure_package_files")
                .execute(&pool)
                .await
                .unwrap();
            if was_merged {
                left.repeats_ana(&pool).await;
            }
            assert_eq!(left.goes_with_bia(&pool).await, (1, true), "{was_merged}");

            sqlx::query(
                "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() \
                 WHERE id = $1 OR merged_into_id = $1",
            )
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();
            assert_eq!(left.goes_with_bia(&pool).await, (0, false), "{was_merged}");
            sqlx::query("UPDATE customers.departure_contacts SET original_erased_at = now() WHERE contact_id = $1")
                .bind(ana)
                .execute(&pool)
                .await
                .unwrap();
            assert_eq!(left.goes_with_bia(&pool).await, (1, true), "{was_merged}");

            for sql in [
                "INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, was_seen, \
                 takes_commission) VALUES ($1, $2, $3, true, true)",
                "INSERT INTO customers.departure_contests (workspace_id, departure_id, deal_id, reason, contested_at) \
                 VALUES ($1, $2, $3, 'Ana Inventada quer ficar', now())",
            ] {
                let sql = sqlx::query(sql)
                    .bind(left.workspace_id)
                    .bind(left.departure_id);
                sql.bind(left.deal.id()).execute(&pool).await.unwrap();
            }

            // Then Ana asks.
            let mut tx = pool.begin().await.unwrap();
            request::hold(&mut tx, left.of(&left.ana)).await.unwrap();
            request::erase_what_waits(
                &mut tx,
                no_properties().as_ref(),
                left.of(&left.ana),
                CustomerRequestAnswer::Done,
                clock::now(),
            )
            .await
            .unwrap();
            tx.commit().await.unwrap();
            assert_eq!(left.goes_with_bia(&pool).await, (0, false), "{was_merged}");
            let reasons =
                "SELECT count(reason) FROM customers.departure_contests WHERE workspace_id = $1";
            let reasons: i64 = sqlx::query_scalar(reasons)
                .bind(left.workspace_id)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(reasons, 0, "{was_merged}");
        }
    }

    /// The files erased, or None while something keeps the copy.
    async fn by_the_term(pool: &PgPool, departed: Departed) -> Option<usize> {
        let originals =
            PostgresOriginalTermRepository::new(pool.clone(), encryption(), no_properties());
        let now = clock::now() + time::Duration::days(31);
        assert!(originals.due(now).await.unwrap().contains(&departed));
        let outside = originals.copy_outside(departed, now).await.unwrap();
        let erased = originals.erase(departed, &outside, now).await.unwrap();
        erased.map(|keys| keys.len())
    }

    async fn swept(pool: &PgPool) -> usize {
        let originals =
            PostgresOriginalTermRepository::new(pool.clone(), encryption(), no_properties());
        let mut keys = 0;
        for of in originals.shared_files().await.unwrap() {
            let gone = originals.erase_shared_files(of, &[], clock::now()).await;
            keys += gone.unwrap().len();
        }
        keys
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn what_names_nobody_stays_until_the_last_customer_of_the_deal_has_it(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        let notes = async || -> i64 {
            sqlx::query_scalar("SELECT count(body) FROM customers.activities")
                .fetch_one(&pool)
                .await
                .unwrap()
        };
        left.copy(&pool, &left.ana).await;
        left.forgets_the_files(&pool).await;
        assert_eq!(by_the_term(&pool, left.of(&left.ana)).await, Some(0));
        assert_eq!(left.goes_with_bia(&pool).await, (1, true));
        assert_eq!((notes().await, swept(&pool).await), (1, 0));

        left.copy(&pool, &left.bia).await;
        assert_eq!(by_the_term(&pool, left.of(&left.bia)).await, Some(0));
        assert_eq!(notes().await, 0, "nobody is left in the deal");
        for (contact, end) in [(&left.ana, "arrived_at"), (&left.bia, "erased_at")] {
            assert_eq!(swept(&pool).await, 0, "a package still waits");
            let sql = format!(
                "UPDATE customers.departure_packages SET content = NULL, {end} = now() WHERE contact_id = $1"
            );
            let sql = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(contact.id());
            sql.execute(&pool).await.unwrap();
        }
        assert_eq!(swept(&pool).await, 1);
        let listed: i64 = sqlx::query_scalar("SELECT count(*) FROM customers.departure_files")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((listed, swept(&pool).await), (0, 0));
    }

    /// The record merged into Ana was taken out of the deal, and Bia still goes with it.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_term_erases_a_merged_record_too_and_takes_nothing_from_bia(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        left.copy(&pool, &left.ana).await;
        left.forgets_the_files(&pool).await;
        let merged = left.repeats_ana(&pool).await;
        assert_eq!(by_the_term(&pool, left.of(&left.ana)).await, Some(0));
        let erased: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM customers.contacts WHERE anonymized_at IS NOT NULL ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(erased, [left.ana.id(), merged]);
        assert_eq!(left.goes_with_bia(&pool).await, (1, true));
    }

    /// Whatever the broker answers, what may be of Ana does not go with Bia any more.
    #[sqlx::test(migrations = "./migrations")]
    async fn asked_after_the_term_counts_like_asked_before_it(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for (kind, goes) in [("erasure", (0, false)), ("correction", (1, true))] {
            let left = left(&pool).await;
            left.copy(&pool, &left.ana).await;
            left.forgets_the_files(&pool).await;
            assert_eq!(by_the_term(&pool, left.of(&left.ana)).await, Some(0));
            assert_eq!(left.goes_with_bia(&pool).await, (1, true));
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, \
                 recorded_by_member_id, recorded_by_user_id, created_at, answer_until) \
                 VALUES ($1, $2, $3, $4, $5, $6, $6, now(), current_date + 10)",
            )
            .bind(id)
            .bind(left.workspace_id)
            .bind(left.departure_id)
            .bind(left.ana.id())
            .bind(kind)
            .bind(left.broker)
            .execute(&pool)
            .await
            .unwrap();
            if kind == "erasure" {
                let mut tx = pool.begin().await.unwrap();
                request::hold(&mut tx, left.of(&left.ana)).await.unwrap();
                let recorded = (id, left.broker);
                let ana = left.of(&left.ana);
                let keys =
                    request::erase_copy(&mut tx, &*no_properties(), ana, recorded, clock::now())
                        .await;
                assert!(matches!(keys.unwrap(), request::Taken::Erased(keys) if keys.is_empty()));
                tx.commit().await.unwrap();
            }
            assert_eq!(left.goes_with_bia(&pool).await, goes, "{kind}");
        }
    }

    /// The broker recorded what Ana asked for, and Bia is copied after Ana left by the term.
    #[sqlx::test(migrations = "./migrations")]
    async fn an_erasure_passed_on_counts_with_any_answer_and_a_correction_never(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for (kind, answer, is_repeated, goes) in [
            ("erasure", None, false, (0, false)),
            ("erasure", None, true, (0, false)),
            ("erasure", Some("refused"), false, (0, false)),
            ("erasure", Some("expired"), false, (0, false)),
            ("correction", None, false, (1, true)),
        ] {
            let left = left(&pool).await;
            let case = format!("{kind} {answer:?} {is_repeated}");
            left.copy(&pool, &left.ana).await;
            sqlx::query("DELETE FROM customers.departure_package_files")
                .execute(&pool)
                .await
                .unwrap();
            if is_repeated {
                left.repeats_ana(&pool).await;
            }
            for sql in [
                "INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, was_seen, \
                 takes_commission) VALUES ($1, $2, $3, true, true)",
                "INSERT INTO customers.departure_contests (workspace_id, departure_id, deal_id, reason, contested_at) \
                 VALUES ($1, $2, $3, 'Ana Inventada quer ficar', now())",
            ] {
                let sql = sqlx::query(sql)
                    .bind(left.workspace_id)
                    .bind(left.departure_id);
                sql.bind(left.deal.id()).execute(&pool).await.unwrap();
            }
            sqlx::query(
                "INSERT INTO customers.broker_requests (id, workspace_id, departure_id, contact_id, kind, \
                 created_at, told_on, answer, answered_at) SELECT gen_random_uuid(), $1, $2, $3, $4, now(), \
                 now()::date, $5, CASE WHEN $5 IS NOT NULL THEN now() END",
            )
            .bind(left.workspace_id)
            .bind(left.departure_id)
            .bind(left.ana.id())
            .bind(kind)
            .bind(answer)
            .execute(&pool)
            .await
            .unwrap();
            assert_eq!(left.goes_with_bia(&pool).await, goes, "before: {case}");
            assert_eq!(by_the_term(&pool, left.of(&left.ana)).await, Some(0));
            assert_eq!(left.goes_with_bia(&pool).await, goes, "after: {case}");

            let (reasons, answer): (i64, String) = sqlx::query_as(
                "SELECT (SELECT count(reason) FROM customers.departure_contests WHERE workspace_id = $1), \
                 (SELECT max(answer) FROM customers.broker_requests WHERE workspace_id = $1)",
            )
            .bind(left.workspace_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(reasons, i64::from(kind == "correction"), "{case}");
            assert_ne!(answer, "done", "{case}");
        }
    }

    /// Caio is a customer of the agency, and was taken out of the deal.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_term_leaves_a_deal_with_a_customer_of_the_agency_whole(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        for contact in [&left.ana, &left.bia] {
            left.copy(&pool, contact).await;
        }
        let caio = insert_contact(&pool, left.workspace_id, "Caio Inventado").await;
        sqlx::query(
            "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, occurred_at, \
             created_at, updated_at) VALUES (gen_random_uuid(), $1, $2, $3, 'party_removed', $4, now(), now(), now())",
        )
        .bind(left.workspace_id)
        .bind(left.deal.id())
        .bind(caio.id())
        .bind(serde_json::json!({ "role": { "role": "seller" } }))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE customers.deals SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        for contact in [&left.ana, &left.bia] {
            assert_eq!(by_the_term(&pool, left.of(contact)).await, Some(0));
        }
        sqlx::query("UPDATE customers.departure_packages SET content = NULL, arrived_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(swept(&pool).await, 0);
        let kept: i64 = sqlx::query_scalar(
            "SELECT count(body) FROM customers.activities WHERE body = 'Nota do corretor'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(kept, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_file_without_a_name_goes_only_while_everyone_of_the_deal_goes(pool: PgPool) {
        let left = left(&pool).await;
        assert_eq!(left.goes_with_bia(&pool).await, (1, true));

        let agencys = insert_contact(&pool, left.workspace_id, "Caio Inventado").await;
        let removed = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, occurred_at, \
             created_at, updated_at) VALUES ($1, $2, $3, $4, 'party_removed', $5, now(), now(), now())",
        )
        .bind(removed)
        .bind(left.workspace_id)
        .bind(left.deal.id())
        .bind(agencys.id())
        .bind(serde_json::json!({ "role": { "role": "seller" } }))
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(left.goes_with_bia(&pool).await, (0, false));

        // Who was taken out is a customer of the broker too.
        sqlx::query("UPDATE customers.activities SET contact_id = $2 WHERE id = $1")
            .bind(removed)
            .bind(left.ana.id())
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(left.goes_with_bia(&pool).await, (1, true));

        let mut conn = pool.acquire().await.unwrap();
        erase_contact(
            &mut conn,
            left.workspace_id,
            left.ana.id(),
            Cause::Request {
                reach: Reach::Everything,
                knows_already: &[],
            },
            clock::now(),
        )
        .await
        .unwrap();
        assert_eq!(left.goes_with_bia(&pool).await, (0, false));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_erasure_reaches_the_file_without_a_name_in_the_package_of_another(pool: PgPool) {
        for (was_taken_out, was_merged) in [(false, false), (true, false), (true, true)] {
            let left = left(&pool).await;
            for sql in [
                "INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, was_seen, \
                 takes_commission) VALUES ($1, $2, $3, true, true)",
                "INSERT INTO customers.departure_contests (workspace_id, departure_id, deal_id, reason, contested_at) \
                 VALUES ($1, $2, $3, 'Ana Inventada quer ficar', now())",
            ] {
                let sql = sqlx::query(sql)
                    .bind(left.workspace_id)
                    .bind(left.departure_id);
                sql.bind(left.deal.id()).execute(&pool).await.unwrap();
            }
            left.copy(&pool, &left.bia).await;
            assert_eq!(left.copied(&pool).await, 1);
            if was_taken_out {
                for sql in [
                    "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, \
                     occurred_at, created_at, updated_at) SELECT gen_random_uuid(), workspace_id, deal_id, contact_id, \
                     'party_removed', '{\"role\":{\"role\":\"buyer\"}}', now(), now(), now() \
                     FROM customers.deal_parties WHERE contact_id = $1",
                    "DELETE FROM customers.deal_parties WHERE contact_id = $1",
                ] {
                    let sql = sqlx::query(sql).bind(left.ana.id());
                    sql.execute(&pool).await.unwrap();
                }
            }
            let mut erased = left.ana.id();
            if was_merged {
                erased = insert_contact(&pool, left.workspace_id, "Ana Unida")
                    .await
                    .id();
                sqlx::query("UPDATE customers.contacts SET merged_into_id = $2, deleted_at = now() WHERE id = $1")
                    .bind(left.ana.id())
                    .bind(erased)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            let mut conn = pool.acquire().await.unwrap();
            erase_contact(
                &mut conn,
                left.workspace_id,
                erased,
                Cause::Request {
                    reach: Reach::Everything,
                    knows_already: &[],
                },
                clock::now(),
            )
            .await
            .unwrap();
            assert_eq!(left.copied(&pool).await, 0, "{was_taken_out} {was_merged}");
            let reasons: i64 =
                sqlx::query_scalar("SELECT count(reason) FROM customers.departure_contests")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(reasons, 0, "{was_taken_out} {was_merged}");
            sqlx::query("DELETE FROM customers.contact_documents WHERE workspace_id = $1")
                .bind(left.workspace_id)
                .execute(&pool)
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_copy_waits_for_the_erasure_of_another_customer_of_the_deal(pool: PgPool) {
        let left = left(&pool).await;
        let mut erasing = pool.begin().await.unwrap();
        erase_contact(
            &mut erasing,
            left.workspace_id,
            left.ana.id(),
            Cause::Request {
                reach: Reach::Everything,
                knows_already: &[],
            },
            clock::now(),
        )
        .await
        .unwrap();
        let erase = commit_when_awaited(&pool, erasing);
        tokio::join!(left.copy(&pool, &left.bia), erase);
        assert_eq!(left.copied(&pool).await, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn two_customers_of_a_deal_arrive_in_it_at_different_moments(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        let own_id = Uuid::now_v7();
        sqlx::query(
            "WITH follow_up AS (INSERT INTO customers.follow_ups (id, workspace_id, contact_id, action, due_on, \
             action_id, action_user_id, is_visit, property_id, note, created_at, updated_at) \
             VALUES ($1, $2, $3, 'Ligar com calma', '2027-01-10', $1, $1, true, $1, 'Levar a chave', now(), now()) RETURNING id) \
             INSERT INTO customers.departure_follow_ups (workspace_id, departure_id, follow_up_id) \
             SELECT $2, $4, id FROM follow_up",
        )
        .bind(Uuid::now_v7())
        .bind(left.workspace_id)
        .bind(left.ana.id())
        .bind(left.departure_id)
        .execute(&pool)
        .await
        .unwrap();
        for contact in [&left.ana, &left.bia] {
            left.copy(&pool, contact).await;
        }
        // The code of the attempt belongs to the request, and not to the follow-up that arrives. The property of a
        // visit stays in the agency.
        let codes = async || -> Vec<(bool, bool)> {
            sqlx::query_as(
                "SELECT action_id IS NULL AND property_id IS NULL, \
                 action_user_id IS NULL AND is_visit AND note = 'Levar a chave' FROM customers.follow_ups \
                 WHERE workspace_id = $1 AND action = 'Ligar com calma'",
            )
            .bind(own_id)
            .fetch_all(&pool)
            .await
            .unwrap()
        };
        let read = async || -> (i64, i64, i64, i64, i64) {
            sqlx::query_as(
                "SELECT (SELECT count(*) FROM customers.contacts WHERE workspace_id = $1), \
                 (SELECT count(*) FROM customers.deals WHERE workspace_id = $1), \
                 (SELECT count(*) FROM customers.deal_parties WHERE workspace_id = $1), \
                 (SELECT count(*) FROM customers.activities WHERE workspace_id = $1 AND body = 'Nota do corretor'), \
                 (SELECT count(content) FROM customers.departure_package_deals)",
            )
            .bind(own_id)
            .fetch_one(&pool)
            .await
            .unwrap()
        };

        let mut interrupted = pool.begin().await.unwrap();
        left.arrive(&mut interrupted, &left.ana, own_id).await;
        interrupted.rollback().await.unwrap();
        assert_eq!(read().await, (0, 0, 0, 0, 1));

        let mut conn = pool.acquire().await.unwrap();
        left.arrive(&mut conn, &left.ana, own_id).await;
        assert_eq!(read().await, (1, 1, 1, 1, 1));
        assert_eq!(codes().await, [(true, true)]);
        left.arrive(&mut conn, &left.ana, own_id).await;
        assert_eq!(
            read().await,
            (1, 1, 1, 1, 1),
            "an empty package brings nothing"
        );
        left.arrive(&mut conn, &left.bia, own_id).await;
        assert_eq!(read().await, (2, 1, 2, 1, 0));

        let missing: Vec<(Uuid, Vec<String>)> = sqlx::query_as(
            "SELECT contact_id, missing_files FROM customers.arrivals WHERE missing_files <> '{}'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let [(ana_there, files)] = &missing[..] else {
            panic!("{missing:?}");
        };
        assert_eq!(*files, ["rg.pdf"]);
        erase_contact(
            &mut conn,
            own_id,
            *ana_there,
            Cause::Request {
                reach: Reach::Everything,
                knows_already: &[],
            },
            clock::now(),
        )
        .await
        .unwrap();
        let (named, kept): (i64, bool) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM customers.arrivals WHERE missing_files <> '{}'), \
             (SELECT anonymized_at IS NULL FROM customers.contacts WHERE id = $1)",
        )
        .bind(left.ana.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((named, kept), (0, true));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn what_a_customer_looks_for_arrives_only_when_nobody_else_wrote_in_it(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for (is_of_the_broker, has_other_author, arrives) in [
            (true, false, true),
            (true, true, false),
            (false, false, false),
        ] {
            let left = left(&pool).await;
            sqlx::query(
                "INSERT INTO customers.property_searches (workspace_id, contact_id, purpose, state, city, districts, \
                 categories, bedrooms_from, price_from_cents, price_to_cents, recorded_by_user_id, has_other_author, \
                 updated_at) VALUES ($1, $2, 'rent', 'GO', 'Goiânia', '{Setor Bueno}', '{house}', 2, 100, 200, $3, $4, now())",
            )
            .bind(left.workspace_id)
            .bind(left.ana.id())
            .bind(if is_of_the_broker { left.broker } else { Uuid::now_v7() })
            .bind(has_other_author)
            .execute(&pool)
            .await
            .unwrap();
            left.copy(&pool, &left.ana).await;
            let own_id = Uuid::now_v7();
            let mut conn = pool.acquire().await.unwrap();
            left.arrive(&mut conn, &left.ana, own_id).await;
            let there: Vec<(String, Uuid, i64)> = sqlx::query_as(
                "SELECT concat_ws(' ', purpose, state, city, districts, categories, bedrooms_from, price_from_cents, \
                 price_to_cents), recorded_by_user_id, version FROM customers.property_searches WHERE workspace_id = $1",
            )
            .bind(own_id)
            .fetch_all(&pool)
            .await
            .unwrap();
            let whole = r#"rent GO Goiânia {"Setor Bueno"} {house} 2 100 200"#;
            let expected = arrives.then(|| (whole.to_string(), left.broker, 1));
            assert_eq!(
                there,
                Vec::from_iter(expected),
                "{is_of_the_broker} {has_other_author}"
            );
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_second_customer_arrives_whatever_the_broker_did_with_the_first(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for state in ["edited", "erased", "removed"] {
            let left = left(&pool).await;
            let own_id = Uuid::now_v7();
            for contact in [&left.ana, &left.bia] {
                left.copy(&pool, contact).await;
            }
            let mut conn = pool.acquire().await.unwrap();
            left.arrive(&mut conn, &left.ana, own_id).await;
            let (ana_there, deal_there): (Uuid, Uuid) = sqlx::query_as(
                "SELECT contact_id, deal_id FROM customers.deal_parties WHERE workspace_id = $1",
            )
            .bind(own_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            let changes = match state {
                "edited" => [
                    "UPDATE customers.contacts SET name = 'Editada', version = version + 1 WHERE id = $1",
                    "UPDATE customers.deals SET property_title = 'Editado', version = version + 1 WHERE id = $1",
                ],
                _ => [
                    "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
                    "UPDATE customers.deals SET deleted_at = now() WHERE id = $1",
                ],
            };
            if state == "erased" {
                let deals = [deal_there];
                erase(
                    &mut conn,
                    &*no_properties(),
                    own_id,
                    ana_there,
                    &deals,
                    Cause::Request {
                        reach: Reach::Everything,
                        knows_already: &[],
                    },
                    clock::now(),
                )
                .await
                .unwrap();
            } else {
                for (sql, id) in changes.into_iter().zip([ana_there, deal_there]) {
                    sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
                }
            }
            let read = async || -> (serde_json::Value, serde_json::Value, i64) {
                sqlx::query_as(
                    "SELECT to_jsonb(c), to_jsonb(d) - '{version,updated_at}'::text[], \
                     (SELECT count(body) FROM customers.activities WHERE deal_id = d.id) \
                     FROM customers.contacts c, customers.deals d WHERE c.id = $1 AND d.id = $2",
                )
                .bind(ana_there)
                .bind(deal_there)
                .fetch_one(&pool)
                .await
                .unwrap()
            };
            let before = read().await;

            left.arrive(&mut conn, &left.bia, own_id).await;

            assert_eq!(read().await, before, "{state}");
            let parties: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT p.deal_id, c.name FROM customers.deal_parties p JOIN customers.contacts c ON c.id = p.contact_id \
                 WHERE p.workspace_id = $1 AND p.contact_id <> $2",
            )
            .bind(own_id)
            .bind(ana_there)
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(parties, [(deal_there, "Bia Inventada".into())], "{state}");
        }
    }

    /// Ana arrived and was erased in the account of the broker, also in another record, before Bia arrives.
    #[sqlx::test(migrations = "./migrations")]
    async fn what_may_be_of_who_was_erased_there_does_not_come_with_another_customer(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for state in ["there", "erased", "merged", "restored"] {
            let left = left(&pool).await;
            let own_id = Uuid::now_v7();
            left.copy_with_the_rest_in_bia(&pool).await;

            let mut conn = pool.acquire().await.unwrap();
            left.arrive(&mut conn, &left.ana, own_id).await;
            let other = insert_contact(&pool, own_id, "Ana Repetida").await;
            let sql = match state {
                "there" => "SELECT $1, $2",
                "restored" => {
                    "DELETE FROM customers.arrivals WHERE workspace_id = $1 AND contact_id <> $2"
                }
                "erased" => {
                    "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() \
                     WHERE workspace_id = $1 AND id <> $2"
                }
                _ => {
                    "UPDATE customers.contacts SET deleted_at = now(), anonymized_at = CASE WHEN id = $2 THEN now() END, \
                     merged_into_id = CASE WHEN id <> $2 THEN $2 END WHERE workspace_id = $1"
                }
            };
            sqlx::query(sql)
                .bind(own_id)
                .bind(other.id())
                .execute(&pool)
                .await
                .unwrap();
            left.arrive(&mut conn, &left.bia, own_id).await;

            let (follow_ups, missing) = left.arrived_in(&pool, own_id).await;
            let expected = if state == "there" {
                (vec!["Da Bia", "Do negócio"], 1)
            } else {
                (vec!["Da Bia"], 0)
            };
            let follow_ups: Vec<&str> = follow_ups.iter().map(String::as_str).collect();
            assert_eq!((follow_ups, missing), expected, "{state}");
        }
    }

    /// The same, at the same instant: the second one waits for the first.
    #[sqlx::test(migrations = "./migrations")]
    async fn an_erasure_there_and_the_arrival_of_another_customer_wait_for_each_other(
        pool: PgPool,
    ) {
        shared_kernel::migrate(&pool).await.unwrap();
        for erases_first in [true, false] {
            let left = left(&pool).await;
            let own_id = Uuid::now_v7();
            left.copy_with_the_rest_in_bia(&pool).await;
            let mut conn = pool.acquire().await.unwrap();
            left.arrive(&mut conn, &left.ana, own_id).await;
            let (ana_there, deal_there): (Uuid, Uuid) = sqlx::query_as(
                "SELECT contact_id, deal_id FROM customers.deal_parties WHERE workspace_id = $1",
            )
            .bind(own_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            let mut first = pool.begin().await.unwrap();
            if erases_first {
                let cause = Cause::Request {
                    reach: Reach::Everything,
                    knows_already: &[],
                };
                let deals = [deal_there];
                erase(
                    &mut first,
                    &*no_properties(),
                    own_id,
                    ana_there,
                    &deals,
                    cause,
                    clock::now(),
                )
                .await
                .unwrap();
                let arrive = async {
                    let mut tx = pool.begin().await.unwrap();
                    left.arrive(&mut tx, &left.bia, own_id).await;
                    tx.commit().await.unwrap();
                };
                tokio::join!(arrive, commit_when_awaited(&pool, first));
            } else {
                left.arrive(&mut first, &left.bia, own_id).await;
                let repository =
                    PostgresPrivacyRepository::new(pool.clone(), encryption(), no_properties());
                let author = actor(own_id, &[]);
                let audit = |erased: &Erased| contact_anonymized(&author, ana_there, erased);
                let (scope, name) = (Scope::everything_in(own_id), "Ana Inventada");
                let shown = ShownToErase::default();
                let anonymize =
                    repository.anonymize(scope, ana_there, name, &shown, clock::now(), &audit);
                let (result, ()) = tokio::join!(anonymize, commit_when_awaited(&pool, first));
                assert!(matches!(result.unwrap(), AnonymizeResult::Anonymized(_)));
            }

            let names: Vec<String> = sqlx::query_scalar(
                "SELECT name FROM customers.contacts WHERE workspace_id = $1 ORDER BY name",
            )
            .bind(own_id)
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(names, ["Bia Inventada", "Pessoa removida"]);
            let arrived = left.arrived_in(&pool, own_id).await;
            // Who arrived before the erasure has what a deal of two people keeps with the other one.
            let expected = if erases_first {
                (vec!["Da Bia".to_owned()], 0)
            } else {
                (vec!["Da Bia".to_owned(), "Do negócio".to_owned()], 1)
            };
            assert_eq!(arrived, expected, "erases first: {erases_first}");
        }
    }

    /// Without their deal: only the referral, of Bia by Ana, joins them.
    async fn joined_by_a_referral(pool: &PgPool) -> Left {
        let left = left(pool).await;
        for sql in [
            "DELETE FROM customers.departure_files WHERE workspace_id = $1",
            "DELETE FROM customers.activities WHERE workspace_id = $1",
            "DELETE FROM customers.deal_parties WHERE workspace_id = $1",
        ] {
            let sql = sqlx::query(sql).bind(left.workspace_id);
            sql.execute(pool).await.unwrap();
        }
        sqlx::query(
            "INSERT INTO customers.referrals (workspace_id, contact_id, referrer_id, recorded_at, recorded_by_user_id) \
             VALUES ($1, $2, $3, now(), $4)",
        )
        .bind(left.workspace_id)
        .bind(left.bia.id())
        .bind(left.ana.id())
        .bind(left.broker)
        .execute(pool)
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let departure = (left.workspace_id, left.departure_id);
        let both = [&left.ana, &left.bia].map(Contact::id);
        referrals::insert(&mut conn, &encryption(), departure, left.broker, &both)
            .await
            .unwrap();
        for contact in [&left.ana, &left.bia] {
            left.copy(pool, contact).await;
        }
        left
    }

    /// The referrals that arrived in the individual account `own_id`, and the ones still on the way.
    async fn referrals_there(pool: &PgPool, left: &Left, own_id: Uuid) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM customers.referrals WHERE workspace_id = $1), \
             (SELECT count(*) FROM customers.departure_referrals WHERE workspace_id = $2)",
        )
        .bind(own_id)
        .bind(left.workspace_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_two_of_a_referral_arriving_at_the_same_time_bring_it(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for ana_first in [true, false] {
            let left = joined_by_a_referral(&pool).await;
            let own_id = Uuid::now_v7();
            let (one, other) = match ana_first {
                true => (&left.ana, &left.bia),
                false => (&left.bia, &left.ana),
            };
            let mut first = pool.begin().await.unwrap();
            left.arrive(&mut first, one, own_id).await;
            let second = async {
                let mut tx = pool.begin().await.unwrap();
                left.arrive(&mut tx, other, own_id).await;
                tx.commit().await.unwrap();
            };
            tokio::join!(second, commit_when_awaited(&pool, first));
            let there = referrals_there(&pool, &left, own_id).await;
            assert_eq!(there, (1, 1), "Ana first: {ana_first}");
        }
    }

    /// The agency already erased its copy of Bia, and erases the one of Ana, who arrived, while Bia arrives.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_term_and_an_arrival_at_the_same_time_leave_no_referral_on_the_way(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for erases_first in [true, false] {
            let left = joined_by_a_referral(&pool).await;
            let own_id = Uuid::now_v7();
            assert_eq!(by_the_term(&pool, left.of(&left.bia)).await, Some(0));
            let mut first = pool.begin().await.unwrap();
            left.arrive(&mut first, &left.ana, own_id).await;
            first.commit().await.unwrap();

            let mut first = pool.begin().await.unwrap();
            if erases_first {
                erase(
                    &mut first,
                    &*no_properties(),
                    left.workspace_id,
                    left.ana.id(),
                    &[],
                    Cause::Term,
                    clock::now(),
                )
                .await
                .unwrap();
                let arrive = async {
                    let mut tx = pool.begin().await.unwrap();
                    left.arrive(&mut tx, &left.bia, own_id).await;
                    tx.commit().await.unwrap();
                };
                tokio::join!(arrive, commit_when_awaited(&pool, first));
            } else {
                left.arrive(&mut first, &left.bia, own_id).await;
                let erased = by_the_term(&pool, left.of(&left.ana));
                let (erased, ()) = tokio::join!(erased, commit_when_awaited(&pool, first));
                assert_eq!(erased, Some(0));
            }
            let there = referrals_there(&pool, &left, own_id).await;
            assert_eq!(there, (1, 0), "erases first: {erases_first}");
        }
    }

    /// Ana, who referred Bia, is erased in the individual account while Bia arrives there.
    #[sqlx::test(migrations = "./migrations")]
    async fn an_erasure_there_and_an_arrival_at_the_same_time_leave_no_referral_on_the_way(
        pool: PgPool,
    ) {
        shared_kernel::migrate(&pool).await.unwrap();
        for erases_first in [true, false] {
            let left = joined_by_a_referral(&pool).await;
            let own_id = Uuid::now_v7();
            let mut conn = pool.acquire().await.unwrap();
            left.arrive(&mut conn, &left.ana, own_id).await;
            let ana_there: Uuid =
                sqlx::query_scalar("SELECT id FROM customers.contacts WHERE workspace_id = $1")
                    .bind(own_id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(referrals_there(&pool, &left, own_id).await, (0, 1));

            let mut first = pool.begin().await.unwrap();
            if erases_first {
                let cause = Cause::Request {
                    reach: Reach::Everything,
                    knows_already: &[],
                };
                erase(
                    &mut first,
                    &*no_properties(),
                    own_id,
                    ana_there,
                    &[],
                    cause,
                    clock::now(),
                )
                .await
                .unwrap();
                let arrive = async {
                    let mut tx = pool.begin().await.unwrap();
                    left.arrive(&mut tx, &left.bia, own_id).await;
                    tx.commit().await.unwrap();
                };
                tokio::join!(arrive, commit_when_awaited(&pool, first));
            } else {
                left.arrive(&mut first, &left.bia, own_id).await;
                let repository =
                    PostgresPrivacyRepository::new(pool.clone(), encryption(), no_properties());
                let author = actor(own_id, &[]);
                let audit = |erased: &Erased| contact_anonymized(&author, ana_there, erased);
                let (scope, name) = (Scope::everything_in(own_id), "Ana Inventada");
                let shown = ShownToErase::default();
                let anonymize =
                    repository.anonymize(scope, ana_there, name, &shown, clock::now(), &audit);
                let (result, ()) = tokio::join!(anonymize, commit_when_awaited(&pool, first));
                assert!(matches!(result.unwrap(), AnonymizeResult::Anonymized(_)));
            }
            // Bia keeps that somebody referred her when she arrived before the erasure.
            let expected = if erases_first { (0, 0) } else { (1, 0) };
            let there = referrals_there(&pool, &left, own_id).await;
            assert_eq!(there, expected, "erases first: {erases_first}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn who_arrives_after_the_term_has_no_documents_and_knows_the_day(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        let own_id = Uuid::now_v7();
        sqlx::query("UPDATE customers.contacts SET document_type = 'cpf', document = '52998224725' WHERE id = $1")
            .bind(left.ana.id())
            .execute(&pool)
            .await
            .unwrap();
        left.copy(&pool, &left.ana).await;
        let package_id = sqlx::query_scalar("SELECT id FROM customers.departure_packages")
            .fetch_one(&pool)
            .await
            .unwrap();
        let package = Arriving {
            package_id,
            departed: left.of(&left.ana),
            user_id: left.broker,
        };
        let day = time::macros::date!(2027 - 01 - 19);
        let mut conn = pool.acquire().await.unwrap();
        assert!(term::hold(&mut conn, package).await.unwrap());
        term::erase_documents(&mut conn, package, day)
            .await
            .unwrap();
        assert!(!term::hold(&mut conn, package).await.unwrap());

        left.arrive(&mut conn, &left.ana, own_id).await;

        type Arrived = (String, Option<String>, Option<Date>, Vec<String>, i64, i64);
        let arrived: Arrived = sqlx::query_as(
            "SELECT c.name, c.document, a.documents_erased_on, a.missing_files, \
             (SELECT count(*) FROM customers.contact_documents WHERE workspace_id = $1), \
             (SELECT count(*) FROM customers.deals WHERE workspace_id = $1) \
             FROM customers.arrivals a JOIN customers.contacts c ON c.id = a.contact_id WHERE a.workspace_id = $1",
        )
        .bind(own_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            arrived,
            ("Ana Inventada".into(), None, Some(day), vec![], 0, 1)
        );
        let told: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM customers.activities WHERE workspace_id = $1 \
             AND body = 'Os documentos foram apagados porque a conta não foi criada até 18/01/2027'",
        )
        .bind(own_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(told, 1, "the history keeps it");
        let origin: Option<String> =
            sqlx::query_scalar("SELECT document FROM customers.contacts WHERE id = $1")
                .bind(left.ana.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(origin.is_some(), "the original has a term of its own");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_file_without_a_name_arrives_with_who_still_waits_after_the_term(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let left = left(&pool).await;
        let own_id = Uuid::now_v7();
        left.copy(&pool, &left.ana).await;
        left.copy(&pool, &left.bia).await;
        let package_id =
            sqlx::query_scalar("SELECT id FROM customers.departure_packages WHERE contact_id = $1")
                .bind(left.ana.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let package = Arriving {
            package_id,
            departed: left.of(&left.ana),
            user_id: left.broker,
        };
        let day = time::macros::date!(2027 - 01 - 19);
        let mut conn = pool.acquire().await.unwrap();
        assert!(term::hold(&mut conn, package).await.unwrap());
        term::erase_documents(&mut conn, package, day)
            .await
            .unwrap();
        assert_eq!(left.copied(&pool).await, 1);

        for contact in [&left.ana, &left.bia] {
            left.arrive(&mut conn, contact, own_id).await;
        }
        let arrived: Vec<(String, Vec<String>)> = sqlx::query_as(
            "SELECT c.name, a.missing_files FROM customers.arrivals a \
             JOIN customers.contacts c ON c.id = a.contact_id ORDER BY c.name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            arrived,
            [
                ("Ana Inventada".into(), vec![]),
                ("Bia Inventada".into(), vec!["rg.pdf".into()])
            ]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_document_the_account_already_has_does_not_repeat(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        for (state, repeats) in [
            ("deleted_at = NULL", true),
            ("deleted_at = now()", false),
            ("deleted_at = now(), merged_into_id = $2", false),
            ("at the same instant", true),
        ] {
            let left = left(&pool).await;
            let own_id = Uuid::now_v7();
            let there = insert_contact(&pool, own_id, "Quem já estava").await;
            let other = insert_contact(&pool, own_id, "Outra pessoa").await;
            let give = "UPDATE customers.contacts SET document_type = 'cpf', document = '52998224725' WHERE id = $1";
            let origin = sqlx::query(give).bind(left.ana.id());
            origin.execute(&pool).await.unwrap();
            left.copy(&pool, &left.ana).await;
            let mut registering = pool.begin().await.unwrap();
            let given = sqlx::query(give).bind(there.id());
            given.execute(&mut *registering).await.unwrap();
            if state != "at the same instant" {
                let sql = format!(
                    "UPDATE customers.contacts SET {state} WHERE id = $1 AND $2::uuid IS NOT NULL"
                );
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(there.id())
                    .bind(other.id())
                    .execute(&mut *registering)
                    .await
                    .unwrap();
                registering.commit().await.unwrap();
                let mut conn = pool.acquire().await.unwrap();
                left.arrive(&mut conn, &left.ana, own_id).await;
            } else {
                let arrive = async {
                    let mut conn = pool.acquire().await.unwrap();
                    left.arrive(&mut conn, &left.ana, own_id).await;
                };
                tokio::join!(arrive, commit_when_awaited(&pool, registering));
            }
            let arrived: (Option<String>, Option<Uuid>) = sqlx::query_as(
                "SELECT c.document, a.repeated_document_of FROM customers.arrivals a \
                 JOIN customers.contacts c ON c.id = a.contact_id WHERE a.workspace_id = $1",
            )
            .bind(own_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            let expected = if repeats {
                (None, Some(there.id()))
            } else {
                (Some("52998224725".into()), None)
            };
            assert_eq!(arrived, expected, "{state}");
        }
    }
}
