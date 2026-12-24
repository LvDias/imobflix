use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::activities::{self, ActivityRow, PackagedEntry};
use super::{contacts, data_facts, stored};
use crate::application::repositories::traits::{Departed, FileCopy};
use crate::enterprise::entities::{Activity, DataBlock, EntryAtDeparture, EntryFate};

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
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedLabel {
    name: String,
    color: String,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedFollowUp {
    deal_id: Option<Uuid>,
    action: String,
    due_on: Date,
    due_time: Option<Time>,
    completed_at: Option<OffsetDateTime>,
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
    loss_reason: Option<String>,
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

/// The files that go with this customer. One without a customer named is in the list of everyone of
/// the deal, and goes with the first. The lock makes an erasure of one of them wait, or be seen.
pub async fn files_of(
    conn: &mut PgConnection,
    departed: Departed,
) -> Result<Vec<FileRow>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.storage_key, t.content_type, t.file_name, t.kind, t.size_bytes, t.created_at, \
         CASE WHEN EXISTS (SELECT FROM customers.departure_deals d WHERE d.departure_id = $2 \
         AND d.deal_id = t.deal_id AND d.status = 'left') THEN t.deal_id END AS deal_id \
         FROM customers.departure_files l JOIN customers.contact_documents t \
         ON t.workspace_id = l.workspace_id AND t.id = l.document_id \
         WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.contact_id = $3 AND t.deleted_at IS NULL \
         AND (t.contact_id IS NOT NULL OR NOT EXISTS (SELECT FROM customers.departure_package_files other \
         JOIN customers.departure_packages p ON p.id = other.package_id \
         WHERE p.departure_id = $2 AND other.document_id = t.id)) \
         ORDER BY t.id FOR SHARE OF t",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_all(conn)
    .await?)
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
    // An erasure holds the customer too: it comes before this, or finds the package written.
    sqlx::query(
        "SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = $2 FOR NO KEY UPDATE",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(&mut *conn)
    .await?;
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
        follow_ups: sqlx::query_as(
            "SELECT d.deal_id, f.action, f.due_on, f.due_time, f.completed_at \
             FROM customers.departure_follow_ups l JOIN customers.follow_ups f \
             ON f.workspace_id = l.workspace_id AND f.id = l.follow_up_id \
             LEFT JOIN customers.departure_deals d ON d.departure_id = l.departure_id \
             AND d.deal_id = f.deal_id AND d.status = 'left' \
             WHERE l.workspace_id = $1 AND l.departure_id = $2 AND f.contact_id = $3 AND f.deleted_at IS NULL \
             AND NOT EXISTS (SELECT FROM customers.deal_parties p WHERE p.workspace_id = $1 \
             AND p.deal_id = f.deal_id AND p.contact_id <> ALL ($4)) ORDER BY f.due_on, f.id",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(contact_id)
        .bind(listed.iter().copied().collect::<Vec<_>>())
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
        sqlx::query(
            "INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, changed_on, value) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(workspace_id)
        .bind(package_id)
        .bind(block.as_str())
        .bind(changed_on)
        .bind(sealed(encryption, &context, &value)?)
        .execute(&mut *conn)
        .await?;
    }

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
    for deal_id in deal_ids {
        let deal = deal(conn, departed, deal_id, broker, &listed).await?;
        let context = format!("customers.departure_package_deal:{departure_id}:{deal_id}");
        sqlx::query(
            "INSERT INTO customers.departure_package_deals (workspace_id, departure_id, deal_id, content) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (departure_id, deal_id) DO NOTHING",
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
         d.due_on, s.name AS stage_name, s.kind AS stage_kind, d.loss_reason FROM customers.deals d \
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
    let everyone = parties.len();
    deal.parties = parties
        .into_iter()
        .filter(|party| listed.contains(&party.contact_id))
        .collect();
    let has_someone_left_out = deal.parties.len() < everyone;
    deal.labels = sqlx::query_as(
        "SELECT l.name, l.color FROM customers.deal_labels c JOIN customers.labels l \
         ON l.workspace_id = c.workspace_id AND l.id = c.label_id \
         WHERE c.workspace_id = $1 AND c.deal_id = $2 AND l.deleted_at IS NULL ORDER BY l.name_key",
    )
    .bind(departed.workspace_id)
    .bind(deal_id)
    .fetch_all(&mut *conn)
    .await?;
    deal.history = history(
        conn,
        departed,
        Some(deal_id),
        broker,
        has_someone_left_out,
        listed,
    )
    .await?;
    // Of the last time it was marked as lost. When nobody can say who did it, it stays.
    let last_loss = deal.history.iter().rev().find(|entry| entry.is_loss());
    if !last_loss.is_some_and(PackagedEntry::has_details) {
        deal.loss_reason = None;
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
    let mut entries = Vec::new();
    for row in rows {
        let activity = Activity::try_from(row)?;
        let data = activity.data();
        let at_departure = EntryAtDeparture {
            was_written_by_the_broker: data.author_id == Some(broker),
            has_someone_left_out,
        };
        let fate = at_departure.fate(&data.content, |id| listed.contains(&id));
        if fate != EntryFate::Stays {
            let by_the_broker = at_departure.was_written_by_the_broker;
            entries.push(PackagedEntry::new(data, fate, by_the_broker));
        }
    }
    Ok(entries)
}
