use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use crate::application::invoice_change::{EntryMove, PaymentOrder, reopen};
use crate::application::repositories::traits::{BilledDay, InvoiceRepository};
use crate::enterprise::entities::{
    BillingDays, Card, Entry, InvoicePayment, InvoicePeriod, InvoiceTotals, PreviousBillingDays,
};
use crate::enterprise::value_objects::{BillingDay, EntryStatus};
use crate::infra::database::references::{Reference, hold_references};

pub struct PostgresInvoiceRepository {
    pool: PgPool,
}

impl PostgresInvoiceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

macro_rules! billed_on {
    () => {
        "coalesce((SELECT move.billed_on FROM finance.invoice_moves AS move \
         WHERE move.workspace_id = entry.workspace_id AND move.entry_id = entry.id \
         AND move.card_id = entry.card_id AND move.entry_date = entry.entry_date), entry_date)"
    };
}

macro_rules! invoice_entries {
    () => {
        concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries AS entry WHERE workspace_id = $1 AND book_id = $2 \
             AND card_id = $3 AND deleted_at IS NULL AND ",
            billed_on!(),
            " BETWEEN $4 AND $5 "
        )
    };
}

macro_rules! active_payments {
    () => {
        "SELECT payment.id, payment.closing_on, payment.paid_on, payment.account_id, \
         coalesce(sum(entry.amount_cents), 0)::bigint AS total, count(entry.id) AS entry_count \
         FROM finance.invoice_payments AS payment LEFT JOIN finance.entries AS entry \
         ON entry.workspace_id = payment.workspace_id AND entry.invoice_payment_id = payment.id \
         AND entry.deleted_at IS NULL WHERE payment.workspace_id = $1 AND payment.book_id = $2 \
         AND payment.card_id = $3 AND payment.deleted_at IS NULL "
    };
}

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    closing_on: Date,
    paid_on: Date,
    account_id: Uuid,
    total: i64,
    entry_count: i64,
}

impl PaymentRow {
    fn of(self, card: &Card) -> InvoicePayment {
        InvoicePayment {
            id: self.id,
            workspace_id: card.workspace_id(),
            book_id: card.book_id(),
            card_id: card.id(),
            closing_on: self.closing_on,
            paid_on: self.paid_on,
            account_id: self.account_id,
            total: self.total,
            entry_count: self.entry_count,
        }
    }
}

fn entries_of(rows: Vec<EntryRow>) -> Result<Vec<Entry>, UseCaseError> {
    rows.into_iter().map(TryInto::try_into).collect()
}

async fn lock_card(conn: &mut PgConnection, card: &Card) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM finance.cards WHERE workspace_id = $1 AND book_id = $2 AND id = $3 \
         AND version = $4 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(card.workspace_id())
    .bind(card.book_id())
    .bind(card.id())
    .bind(card.version())
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(|| UseCaseError::Conflict("card".into()))
}

#[async_trait]
impl InvoiceRepository for PostgresInvoiceRepository {
    async fn previous_days(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<(Uuid, PreviousBillingDays)>, UseCaseError> {
        sqlx::query_as::<_, (Uuid, Date, i16, i16)>(
            "SELECT card_id, valid_until, closing_day, due_day FROM finance.card_previous_days \
             WHERE workspace_id = $1 AND book_id = $2 ORDER BY card_id, valid_until",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(card_id, valid_until, closing, due)| {
            let days = BillingDays {
                closing: BillingDay::new("closing_day", closing.into())?,
                due: BillingDay::new("due_day", due.into())?,
            };
            Ok((card_id, PreviousBillingDays { valid_until, days }))
        })
        .collect()
    }

    async fn billed_days(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<BilledDay>, UseCaseError> {
        sqlx::query_as::<_, (Uuid, Date, String, i64, i64)>(concat!(
            "SELECT card_id, ",
            billed_on!(),
            " AS billed_on, status, sum(amount_cents)::bigint, count(*) \
             FROM finance.entries AS entry WHERE workspace_id = $1 AND book_id = $2 \
             AND card_id IS NOT NULL AND deleted_at IS NULL GROUP BY 1, 2, 3 ORDER BY 1, 2, 3"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(card_id, billed_on, status, cents, count)| {
            Ok(BilledDay {
                card_id,
                billed_on,
                totals: InvoiceTotals::of(EntryStatus::parse(&status)?, cents, count),
            })
        })
        .collect()
    }

    async fn entries(
        &self,
        card: &Card,
        period: &InvoicePeriod,
    ) -> Result<Vec<Entry>, UseCaseError> {
        let rows = sqlx::query_as::<_, EntryRow>(concat!(
            invoice_entries!(),
            "ORDER BY entry_date DESC, id DESC"
        ))
        .bind(card.workspace_id())
        .bind(card.book_id())
        .bind(card.id())
        .bind(period.first_day)
        .bind(period.closing_on)
        .fetch_all(&self.pool)
        .await?;
        entries_of(rows)
    }

    async fn payments(
        &self,
        card: &Card,
        closing_on: Date,
    ) -> Result<Vec<InvoicePayment>, UseCaseError> {
        let rows = sqlx::query_as::<_, PaymentRow>(concat!(
            active_payments!(),
            "AND payment.closing_on = $4 GROUP BY payment.id ORDER BY payment.id"
        ))
        .bind(card.workspace_id())
        .bind(card.book_id())
        .bind(card.id())
        .bind(closing_on)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| row.of(card)).collect())
    }

    async fn payment(&self, card: &Card, id: Uuid) -> Result<Option<InvoicePayment>, UseCaseError> {
        let row = sqlx::query_as::<_, PaymentRow>(concat!(
            active_payments!(),
            "AND payment.id = $4 GROUP BY payment.id"
        ))
        .bind(card.workspace_id())
        .bind(card.book_id())
        .bind(card.id())
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| row.of(card)))
    }

    async fn billed_on(&self, entry: &Entry) -> Result<Date, UseCaseError> {
        sqlx::query_scalar(concat!(
            "SELECT ",
            billed_on!(),
            " FROM finance.entries AS entry WHERE workspace_id = $1 AND book_id = $2 AND id = $3 \
             AND deleted_at IS NULL"
        ))
        .bind(entry.workspace_id())
        .bind(entry.book_id())
        .bind(entry.id())
        .fetch_optional(&self.pool)
        .await?
        .ok_or(UseCaseError::NotFound("entry"))
    }

    async fn pay(&self, order: &PaymentOrder) -> Result<Uuid, UseCaseError> {
        let card = &order.card;
        let (workspace_id, book_id) = (card.workspace_id(), card.book_id());
        let mut tx = self.pool.begin().await?;
        let id = Uuid::now_v7();
        if let Some(previous) = claim_action(&mut tx, &order.action, &[id]).await? {
            return previous
                .first()
                .copied()
                .ok_or(UseCaseError::NotFound("invoice payment"));
        }
        let references = [
            Reference::Book(book_id),
            Reference::Account(order.account_id),
        ];
        hold_references(&mut tx, workspace_id, references).await?;
        lock_card(&mut tx, card).await?;
        let pending = sqlx::query_as::<_, EntryRow>(concat!(
            invoice_entries!(),
            "AND status = $6 ORDER BY id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(card.id())
        .bind(order.period.first_day)
        .bind(order.period.closing_on)
        .bind(EntryStatus::Pending.as_str())
        .fetch_all(&mut *tx)
        .await?;
        let change = order.settle(id, entries_of(pending)?)?;
        let payment = &change.payment;
        sqlx::query(
            "INSERT INTO finance.invoice_payments \
             (id, workspace_id, book_id, card_id, closing_on, paid_on, account_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(payment.id)
        .bind(workspace_id)
        .bind(book_id)
        .bind(payment.card_id)
        .bind(payment.closing_on)
        .bind(payment.paid_on)
        .bind(payment.account_id)
        .execute(&mut *tx)
        .await?;
        write_entries(&mut tx, &change.batch).await?;
        outbox::publish(&mut tx, &change.event).await?;
        tx.commit().await?;
        Ok(payment.id)
    }

    async fn undo(
        &self,
        actor: &Actor,
        card: &Card,
        payment: &InvoicePayment,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(card.book_id());
        hold_references(&mut tx, card.workspace_id(), [book]).await?;
        lock_card(&mut tx, card).await?;
        let undone = sqlx::query(
            "UPDATE finance.invoice_payments SET deleted_at = now() WHERE workspace_id = $1 \
             AND book_id = $2 AND card_id = $3 AND id = $4 AND deleted_at IS NULL",
        )
        .bind(card.workspace_id())
        .bind(card.book_id())
        .bind(card.id())
        .bind(payment.id)
        .execute(&mut *tx)
        .await?;
        if undone.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("invoice payment".into()));
        }
        let settled = sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 AND card_id = $3 \
             AND invoice_payment_id = $4 AND deleted_at IS NULL ORDER BY id"
        ))
        .bind(card.workspace_id())
        .bind(card.book_id())
        .bind(card.id())
        .bind(payment.id)
        .fetch_all(&mut *tx)
        .await?;
        let change = reopen(actor, payment.clone(), entries_of(settled)?)?;
        write_entries(&mut tx, &change.batch).await?;
        outbox::publish(&mut tx, &change.event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn move_entry(&self, change: &EntryMove) -> Result<(), UseCaseError> {
        let (card, entry) = (&change.card, &change.entry);
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(card.book_id());
        hold_references(&mut tx, card.workspace_id(), [book]).await?;
        lock_card(&mut tx, card).await?;
        let moved = sqlx::query(concat!(
            "INSERT INTO finance.invoice_moves \
             (workspace_id, book_id, entry_id, card_id, entry_date, billed_on) \
             SELECT workspace_id, book_id, id, card_id, entry_date, $7 \
             FROM finance.entries AS entry WHERE workspace_id = $1 AND book_id = $2 \
             AND card_id = $3 AND id = $4 AND version = $5 AND deleted_at IS NULL AND ",
            billed_on!(),
            " = $6 ON CONFLICT (entry_id) DO UPDATE SET card_id = excluded.card_id, \
             entry_date = excluded.entry_date, billed_on = excluded.billed_on, updated_at = now()"
        ))
        .bind(card.workspace_id())
        .bind(card.book_id())
        .bind(card.id())
        .bind(entry.id())
        .bind(entry.version())
        .bind(change.billed_before)
        .bind(change.billed_on)
        .execute(&mut *tx)
        .await?;
        if moved.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("entry".into()));
        }
        outbox::publish(&mut tx, &change.event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
