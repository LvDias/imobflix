use std::collections::BTreeSet;

use shared_kernel::{UseCaseError, outbox};
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Entry, EntryData, EntryRecord, Installment};
use crate::enterprise::value_objects::{
    Amount, EntryGroup, EntryOrigin, EntryStatus, Frequency, OriginKind, PaymentMethod,
};

macro_rules! entry_columns {
    () => {
        "id, workspace_id, book_id, entry_date, description, category_id, entry_group, \
         subcategory_id, payment_method, account_id, card_id, amount_cents, status, frequency, \
         note, external_reference, origin, origin_id, transfer_id, invoice_payment_id, \
         installment_series_id, installment_number, installment_count, version"
    };
}

pub(crate) use entry_columns;

#[derive(sqlx::FromRow)]
pub struct EntryRow {
    id: Uuid,
    workspace_id: Uuid,
    book_id: Uuid,
    entry_date: Date,
    description: String,
    category_id: Uuid,
    entry_group: String,
    subcategory_id: Option<Uuid>,
    payment_method: String,
    account_id: Option<Uuid>,
    card_id: Option<Uuid>,
    amount_cents: i64,
    status: String,
    frequency: String,
    note: Option<String>,
    external_reference: Option<String>,
    origin: String,
    origin_id: Option<Uuid>,
    transfer_id: Option<Uuid>,
    invoice_payment_id: Option<Uuid>,
    installment_series_id: Option<Uuid>,
    installment_number: Option<i16>,
    installment_count: Option<i16>,
    version: i32,
}

impl TryFrom<EntryRow> for Entry {
    type Error = UseCaseError;

    fn try_from(row: EntryRow) -> Result<Self, Self::Error> {
        let installment = match (
            row.installment_series_id,
            row.installment_number,
            row.installment_count,
        ) {
            (Some(series_id), Some(number), Some(count)) => Some(Installment {
                series_id,
                number: number.unsigned_abs(),
                count: count.unsigned_abs(),
            }),
            _ => None,
        };
        Ok(Self::restore(EntryRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            book_id: row.book_id,
            group: EntryGroup::parse(&row.entry_group)?,
            installment,
            version: row.version,
            data: EntryData {
                date: row.entry_date,
                description: row.description,
                category_id: row.category_id,
                subcategory_id: row.subcategory_id,
                payment_method: PaymentMethod::parse(&row.payment_method)?,
                account_id: row.account_id,
                card_id: row.card_id,
                amount: Amount::new("amount", row.amount_cents)?,
                status: EntryStatus::parse(&row.status)?,
                frequency: Frequency::parse(&row.frequency)?,
                note: row.note,
                external_reference: row.external_reference,
                origin: EntryOrigin::restore(OriginKind::parse(&row.origin)?, row.origin_id)?,
                transfer_id: row.transfer_id,
                invoice_payment_id: row.invoice_payment_id,
            },
        }))
    }
}

pub async fn claim_action(
    conn: &mut PgConnection,
    action: &Action,
    record_ids: &[Uuid],
) -> Result<Option<Vec<Uuid>>, UseCaseError> {
    let claimed = sqlx::query(
        "INSERT INTO finance.actions (workspace_id, user_id, operation, id, record_ids) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
    )
    .bind(action.workspace_id)
    .bind(action.user_id)
    .bind(action.operation)
    .bind(action.id)
    .bind(record_ids)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if claimed == 1 {
        return Ok(None);
    }
    let previous = sqlx::query_scalar(
        "SELECT record_ids FROM finance.actions \
         WHERE workspace_id = $1 AND user_id = $2 AND operation = $3 AND id = $4",
    )
    .bind(action.workspace_id)
    .bind(action.user_id)
    .bind(action.operation)
    .bind(action.id)
    .fetch_one(conn)
    .await?;
    Ok(Some(previous))
}

pub async fn write_entries(
    conn: &mut PgConnection,
    batch: &EntryBatch,
) -> Result<(), UseCaseError> {
    lock_references(conn, batch).await?;
    lock_entries(conn, batch).await?;
    for entry in batch.created() {
        insert(conn, batch.workspace_id(), entry).await?;
    }
    for (before, after) in batch.updated() {
        if before != after {
            update(conn, batch.workspace_id(), before, after).await?;
        }
    }
    for entry in batch.removed() {
        remove(conn, batch.workspace_id(), entry).await?;
    }
    for event in batch.events()? {
        outbox::publish(conn, &event).await?;
    }
    Ok(())
}

async fn lock_references(conn: &mut PgConnection, batch: &EntryBatch) -> Result<(), UseCaseError> {
    let created = batch.created().iter().map(|entry| (None, entry));
    let updated = batch
        .updated()
        .iter()
        .map(|(before, after)| (Some(before.data()), after));
    let written: Vec<_> = created.chain(updated).collect();
    let newly_used = |reference: fn(&EntryData) -> Option<Uuid>| -> BTreeSet<Uuid> {
        written
            .iter()
            .filter_map(|(before, after)| {
                let used = reference(after.data());
                used.filter(|_| before.and_then(reference) != used)
            })
            .collect()
    };
    let books = written.iter().map(|(_, entry)| entry.book_id()).collect();
    for (sql, ids) in [
        (
            "SELECT id FROM finance.books WHERE workspace_id = $1 AND id = ANY ($2) \
             AND deleted_at IS NULL ORDER BY id FOR SHARE",
            books,
        ),
        (
            "SELECT id FROM finance.categories WHERE workspace_id = $1 AND id = ANY ($2) \
             AND deleted_at IS NULL ORDER BY id FOR SHARE",
            newly_used(|data| Some(data.category_id)),
        ),
        (
            "SELECT id FROM finance.subcategories WHERE workspace_id = $1 AND id = ANY ($2) \
             AND deleted_at IS NULL ORDER BY id FOR SHARE",
            newly_used(|data| data.subcategory_id),
        ),
        (
            "SELECT id FROM finance.accounts WHERE workspace_id = $1 AND id = ANY ($2) \
             AND deleted_at IS NULL ORDER BY id FOR SHARE",
            newly_used(|data| data.account_id),
        ),
    ] {
        if ids.is_empty() {
            continue;
        }
        let ids: Vec<Uuid> = ids.into_iter().collect();
        let locked: Vec<Uuid> = sqlx::query_scalar(sql)
            .bind(batch.workspace_id())
            .bind(&ids)
            .fetch_all(&mut *conn)
            .await?;
        if locked.len() != ids.len() {
            return Err(UseCaseError::Conflict("entry reference".into()));
        }
    }
    lock_cards(conn, batch.workspace_id(), &written).await
}

async fn lock_cards(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    written: &[(Option<&EntryData>, &Entry)],
) -> Result<(), UseCaseError> {
    let touched: Vec<Uuid> = written
        .iter()
        .flat_map(|(before, after)| [before.and_then(|data| data.card_id), after.data().card_id])
        .flatten()
        .collect();
    if touched.is_empty() {
        return Ok(());
    }
    let active: Vec<Uuid> = sqlx::query_as::<_, (Uuid, bool)>(
        "SELECT id, deleted_at IS NULL FROM finance.cards \
         WHERE workspace_id = $1 AND id = ANY ($2) ORDER BY id FOR SHARE",
    )
    .bind(workspace_id)
    .bind(&touched)
    .fetch_all(conn)
    .await?
    .into_iter()
    .filter_map(|(id, is_active)| is_active.then_some(id))
    .collect();
    let needs_active = written.iter().filter_map(|(before, after)| {
        let kept = before.and_then(|before| after.data().card_kept_from(before));
        after.data().card_id.filter(|id| kept != Some(*id))
    });
    if needs_active.into_iter().any(|id| !active.contains(&id)) {
        return Err(UseCaseError::Conflict("entry reference".into()));
    }
    Ok(())
}

async fn lock_entries(conn: &mut PgConnection, batch: &EntryBatch) -> Result<(), UseCaseError> {
    let updated = batch.updated().iter().map(|(before, _)| before);
    let expected: Vec<&Entry> = updated.chain(batch.removed()).collect();
    if expected.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = expected.iter().map(|entry| entry.id()).collect();
    let current: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
        "SELECT book_id, id, version FROM finance.entries \
         WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(batch.workspace_id())
    .bind(&ids)
    .fetch_all(conn)
    .await?;
    if expected
        .iter()
        .any(|entry| !current.contains(&(entry.book_id(), entry.id(), entry.version())))
    {
        return Err(UseCaseError::Conflict("entry".into()));
    }
    Ok(())
}

async fn insert(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    entry: &Entry,
) -> Result<(), UseCaseError> {
    let data = entry.data();
    let installment = entry.installment();
    sqlx::query(concat!(
        "INSERT INTO finance.entries (",
        entry_columns!(),
        ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, \
         $18, $19, $20, $21, $22, $23, $24)"
    ))
    .bind(entry.id())
    .bind(workspace_id)
    .bind(entry.book_id())
    .bind(data.date)
    .bind(&data.description)
    .bind(data.category_id)
    .bind(entry.group().as_str())
    .bind(data.subcategory_id)
    .bind(data.payment_method.as_str())
    .bind(data.account_id)
    .bind(data.card_id)
    .bind(data.amount.cents())
    .bind(data.status.as_str())
    .bind(data.frequency.as_str())
    .bind(&data.note)
    .bind(&data.external_reference)
    .bind(data.origin.kind().as_str())
    .bind(data.origin.id())
    .bind(data.transfer_id)
    .bind(data.invoice_payment_id)
    .bind(installment.map(|installment| installment.series_id))
    .bind(installment.map(|installment| installment.number.cast_signed()))
    .bind(installment.map(|installment| installment.count.cast_signed()))
    .bind(entry.version())
    .execute(conn)
    .await?;
    Ok(())
}

async fn update(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    before: &Entry,
    after: &Entry,
) -> Result<(), UseCaseError> {
    let data = after.data();
    let updated = sqlx::query(
        "UPDATE finance.entries SET entry_date = $5, description = $6, category_id = $7, \
         entry_group = $8, subcategory_id = $9, payment_method = $10, account_id = $11, \
         card_id = $12, amount_cents = $13, status = $14, frequency = $15, note = $16, \
         external_reference = $17, origin = $18, origin_id = $19, transfer_id = $20, \
         invoice_payment_id = $21, version = version + 1, updated_at = now() \
         WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
         AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(before.book_id())
    .bind(before.id())
    .bind(before.version())
    .bind(data.date)
    .bind(&data.description)
    .bind(data.category_id)
    .bind(after.group().as_str())
    .bind(data.subcategory_id)
    .bind(data.payment_method.as_str())
    .bind(data.account_id)
    .bind(data.card_id)
    .bind(data.amount.cents())
    .bind(data.status.as_str())
    .bind(data.frequency.as_str())
    .bind(&data.note)
    .bind(&data.external_reference)
    .bind(data.origin.kind().as_str())
    .bind(data.origin.id())
    .bind(data.transfer_id)
    .bind(data.invoice_payment_id)
    .execute(conn)
    .await?;
    ensure_written(updated.rows_affected())
}

async fn remove(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    entry: &Entry,
) -> Result<(), UseCaseError> {
    let removed = sqlx::query(
        "UPDATE finance.entries SET deleted_at = now(), updated_at = now(), version = version + 1 \
         WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
         AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(entry.book_id())
    .bind(entry.id())
    .bind(entry.version())
    .execute(conn)
    .await?;
    ensure_written(removed.rows_affected())
}

fn ensure_written(rows: u64) -> Result<(), UseCaseError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("entry".into()))
    }
}
