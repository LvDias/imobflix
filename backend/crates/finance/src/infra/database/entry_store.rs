use std::collections::HashSet;

use shared_kernel::{UseCaseError, outbox};
use sqlx::{PgConnection, PgExecutor};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::{CardInstallments, EntryBatch};
use crate::enterprise::entities::{Entry, EntryData, EntryRecord, Installment};
use crate::enterprise::value_objects::{
    Amount, EntryGroup, EntryOrigin, EntryStatus, Frequency, OriginKind, PaymentMethod,
};
use crate::infra::database::references::{Reference, hold_references};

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
    claimed_records(conn, action)
        .await?
        .map(Some)
        .ok_or_else(|| UseCaseError::Conflict("action".into()))
}

pub async fn claimed_records(
    executor: impl PgExecutor<'_>,
    action: &Action,
) -> Result<Option<Vec<Uuid>>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT record_ids FROM finance.actions \
         WHERE workspace_id = $1 AND user_id = $2 AND operation = $3 AND id = $4",
    )
    .bind(action.workspace_id)
    .bind(action.user_id)
    .bind(action.operation)
    .bind(action.id)
    .fetch_optional(executor)
    .await?)
}

pub async fn write_entries(
    conn: &mut PgConnection,
    batch: &EntryBatch,
) -> Result<(), UseCaseError> {
    lock_references(conn, batch).await?;
    lock_entries(conn, batch).await?;
    insert_all(conn, batch.workspace_id(), batch.created()).await?;
    if let Some(installments) = batch.card_installments() {
        bill(conn, installments).await?;
    }
    update_all(conn, batch.workspace_id(), batch.updated()).await?;
    for entry in batch.removed() {
        remove(conn, batch.workspace_id(), entry).await?;
    }
    outbox::publish_all(conn, &batch.events()?).await
}

async fn lock_references(conn: &mut PgConnection, batch: &EntryBatch) -> Result<(), UseCaseError> {
    let created = batch.created().iter().map(|entry| (None, entry));
    let updated = batch
        .updated()
        .iter()
        .map(|(before, after)| (Some(before.data()), after));
    let written: Vec<_> = created.chain(updated).collect();
    let references = written.iter().flat_map(|(before, after)| {
        let data = after.data();
        let new = |reference: fn(&EntryData) -> Option<Uuid>| {
            reference(data).filter(|id| before.and_then(reference) != Some(*id))
        };
        [
            Some(Reference::Book(after.book_id())),
            new(|data| Some(data.category_id)).map(Reference::Category),
            new(|data| data.subcategory_id).map(Reference::Subcategory),
            new(|data| data.account_id).map(Reference::Account),
        ]
        .into_iter()
        .flatten()
    });
    hold_references(conn, batch.workspace_id(), references).await?;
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
    let current: HashSet<(Uuid, Uuid, i32)> = sqlx::query_as(
        "SELECT book_id, id, version FROM finance.entries \
         WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(batch.workspace_id())
    .bind(&ids)
    .fetch_all(conn)
    .await?
    .into_iter()
    .collect();
    if expected
        .iter()
        .any(|entry| !current.contains(&(entry.book_id(), entry.id(), entry.version())))
    {
        return Err(UseCaseError::Conflict("entry".into()));
    }
    Ok(())
}

fn group_changed_meanwhile(error: sqlx::Error) -> UseCaseError {
    let constraint = error
        .as_database_error()
        .and_then(|error| error.constraint());
    if constraint == Some("entries_category_fkey") {
        return UseCaseError::Conflict("entry category".into());
    }
    error.into()
}

fn column<'a, E, T>(entries: &'a [E], value: impl Fn(&'a E) -> T) -> Vec<T> {
    entries.iter().map(value).collect()
}

async fn insert_all(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    entries: &[Entry],
) -> Result<(), UseCaseError> {
    if entries.is_empty() {
        return Ok(());
    }
    sqlx::query(concat!(
        "INSERT INTO finance.entries (",
        entry_columns!(),
        ") SELECT id, $1, book_id, entry_date, description, category_id, entry_group, \
         subcategory_id, payment_method, account_id, card_id, amount_cents, status, frequency, \
         note, external_reference, origin, origin_id, transfer_id, invoice_payment_id, \
         installment_series_id, installment_number, installment_count, version \
         FROM unnest($2::uuid[], $3::uuid[], $4::date[], $5::text[], $6::uuid[], $7::text[], \
         $8::uuid[], $9::text[], $10::uuid[], $11::uuid[], $12::bigint[], $13::text[], \
         $14::text[], $15::text[], $16::text[], $17::text[], $18::uuid[], $19::uuid[], \
         $20::uuid[], $21::uuid[], $22::smallint[], $23::smallint[], $24::integer[]) \
         WITH ORDINALITY AS entry (id, book_id, entry_date, description, category_id, \
         entry_group, subcategory_id, payment_method, account_id, card_id, amount_cents, status, \
         frequency, note, external_reference, origin, origin_id, transfer_id, \
         invoice_payment_id, installment_series_id, installment_number, installment_count, \
         version, position) ORDER BY position"
    ))
    .bind(workspace_id)
    .bind(column(entries, |entry| entry.id()))
    .bind(column(entries, |entry| entry.book_id()))
    .bind(column(entries, |entry| entry.data().date))
    .bind(column(entries, |entry| entry.data().description.as_str()))
    .bind(column(entries, |entry| entry.data().category_id))
    .bind(column(entries, |entry| entry.group().as_str()))
    .bind(column(entries, |entry| entry.data().subcategory_id))
    .bind(column(entries, |entry| {
        entry.data().payment_method.as_str()
    }))
    .bind(column(entries, |entry| entry.data().account_id))
    .bind(column(entries, |entry| entry.data().card_id))
    .bind(column(entries, |entry| entry.data().amount.cents()))
    .bind(column(entries, |entry| entry.data().status.as_str()))
    .bind(column(entries, |entry| entry.data().frequency.as_str()))
    .bind(column(entries, |entry| entry.data().note.as_deref()))
    .bind(column(entries, |entry| {
        entry.data().external_reference.as_deref()
    }))
    .bind(column(entries, |entry| entry.data().origin.kind().as_str()))
    .bind(column(entries, |entry| entry.data().origin.id()))
    .bind(column(entries, |entry| entry.data().transfer_id))
    .bind(column(entries, |entry| entry.data().invoice_payment_id))
    .bind(column(entries, |entry| {
        entry.installment().map(|part| part.series_id)
    }))
    .bind(column(entries, |entry| {
        entry.installment().map(|part| part.number.cast_signed())
    }))
    .bind(column(entries, |entry| {
        entry.installment().map(|part| part.count.cast_signed())
    }))
    .bind(column(entries, |entry| entry.version()))
    .execute(conn)
    .await
    .map_err(group_changed_meanwhile)?;
    Ok(())
}

async fn bill(
    conn: &mut PgConnection,
    installments: &CardInstallments,
) -> Result<(), UseCaseError> {
    let card = &installments.card;
    let (ids, days): (Vec<Uuid>, Vec<Date>) = installments.billed_on.iter().copied().unzip();
    let billed = sqlx::query(
        "INSERT INTO finance.invoice_moves \
         (workspace_id, book_id, entry_id, card_id, entry_date, billed_on) \
         SELECT entry.workspace_id, entry.book_id, entry.id, entry.card_id, entry.entry_date, \
         part.billed_on FROM unnest($5::uuid[], $6::date[]) AS part (entry_id, billed_on) \
         JOIN finance.entries AS entry ON entry.workspace_id = $1 AND entry.book_id = $2 \
         AND entry.card_id = $3 AND entry.id = part.entry_id \
         JOIN finance.cards AS card ON card.workspace_id = $1 AND card.book_id = $2 \
         AND card.id = $3 AND card.version = $4",
    )
    .bind(card.workspace_id())
    .bind(card.book_id())
    .bind(card.id())
    .bind(card.version())
    .bind(&ids)
    .bind(&days)
    .execute(conn)
    .await?;
    if usize::try_from(billed.rows_affected()).ok() != Some(ids.len()) {
        return Err(UseCaseError::Conflict("card".into()));
    }
    Ok(())
}

/// All or none: one that is not in the version it was read in is not written, and the count tells.
async fn update_all(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    updated: &[(Entry, Entry)],
) -> Result<(), UseCaseError> {
    let changed: Vec<_> = updated
        .iter()
        .filter(|(before, after)| before != after)
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let written = sqlx::query(
        "UPDATE finance.entries SET entry_date = entry.entry_date, \
         description = entry.description, category_id = entry.category_id, \
         entry_group = entry.entry_group, subcategory_id = entry.subcategory_id, \
         payment_method = entry.payment_method, account_id = entry.account_id, \
         card_id = entry.card_id, amount_cents = entry.amount_cents, status = entry.status, \
         frequency = entry.frequency, note = entry.note, \
         external_reference = entry.external_reference, origin = entry.origin, \
         origin_id = entry.origin_id, transfer_id = entry.transfer_id, \
         invoice_payment_id = entry.invoice_payment_id, version = entries.version + 1, \
         updated_at = now(), account_changed_at = CASE WHEN entry.touches_account THEN now() \
         ELSE entries.account_changed_at END \
         FROM unnest($2::uuid[], $3::uuid[], $4::integer[], $5::date[], $6::text[], $7::uuid[], \
         $8::text[], $9::uuid[], $10::text[], $11::uuid[], $12::uuid[], $13::bigint[], \
         $14::text[], $15::text[], $16::text[], $17::text[], $18::text[], $19::uuid[], \
         $20::uuid[], $21::uuid[], $22::boolean[]) AS entry (book_id, id, version, entry_date, \
         description, category_id, entry_group, subcategory_id, payment_method, account_id, \
         card_id, amount_cents, status, frequency, note, external_reference, origin, origin_id, \
         transfer_id, invoice_payment_id, touches_account) \
         WHERE entries.workspace_id = $1 AND entries.book_id = entry.book_id \
         AND entries.id = entry.id AND entries.version = entry.version \
         AND entries.deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(column(&changed, |(before, _)| before.book_id()))
    .bind(column(&changed, |(before, _)| before.id()))
    .bind(column(&changed, |(before, _)| before.version()))
    .bind(column(&changed, |(_, after)| after.data().date))
    .bind(column(&changed, |(_, after)| {
        after.data().description.as_str()
    }))
    .bind(column(&changed, |(_, after)| after.data().category_id))
    .bind(column(&changed, |(_, after)| after.group().as_str()))
    .bind(column(&changed, |(_, after)| after.data().subcategory_id))
    .bind(column(&changed, |(_, after)| {
        after.data().payment_method.as_str()
    }))
    .bind(column(&changed, |(_, after)| after.data().account_id))
    .bind(column(&changed, |(_, after)| after.data().card_id))
    .bind(column(&changed, |(_, after)| after.data().amount.cents()))
    .bind(column(&changed, |(_, after)| after.data().status.as_str()))
    .bind(column(&changed, |(_, after)| {
        after.data().frequency.as_str()
    }))
    .bind(column(&changed, |(_, after)| after.data().note.as_deref()))
    .bind(column(&changed, |(_, after)| {
        after.data().external_reference.as_deref()
    }))
    .bind(column(&changed, |(_, after)| {
        after.data().origin.kind().as_str()
    }))
    .bind(column(&changed, |(_, after)| after.data().origin.id()))
    .bind(column(&changed, |(_, after)| after.data().transfer_id))
    .bind(column(&changed, |(_, after)| {
        after.data().invoice_payment_id
    }))
    .bind(column(&changed, |(before, after)| {
        before.account_effect() != after.account_effect()
    }))
    .execute(&mut *conn)
    .await
    .map_err(group_changed_meanwhile)?;
    ensure_written(written.rows_affected(), changed.len())?;
    let left_invoices: Vec<Uuid> = changed
        .iter()
        .filter(|(before, after)| before.leaves_its_invoice(after))
        .map(|(before, _)| before.id())
        .collect();
    if left_invoices.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE finance.invoice_moves SET billed_on = entry_date, updated_at = now() \
         WHERE workspace_id = $1 AND entry_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(left_invoices)
    .execute(conn)
    .await?;
    Ok(())
}

async fn remove(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    entry: &Entry,
) -> Result<(), UseCaseError> {
    let removed = sqlx::query(
        "UPDATE finance.entries SET deleted_at = now(), updated_at = now(), version = version + 1, \
         account_changed_at = CASE WHEN $5 THEN now() ELSE account_changed_at END \
         WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
         AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(entry.book_id())
    .bind(entry.id())
    .bind(entry.version())
    .bind(entry.account_effect().is_some())
    .execute(conn)
    .await?;
    ensure_written(removed.rows_affected(), 1)
}

fn ensure_written(rows: u64, expected: usize) -> Result<(), UseCaseError> {
    if usize::try_from(rows).ok() == Some(expected) {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("entry".into()))
    }
}
