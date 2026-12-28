use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use super::references::{Reference, hold_references};
use crate::application::action::Action;
use crate::application::repositories::traits::{ChargeChange, ChargeRepository, PaymentChange};
use crate::enterprise::entities::{
    ChargeData, ChargePayment, Entry, PAYMENT_DAYS, RecurringCharge,
};
use crate::enterprise::value_objects::{
    Amount, BillingDay, ChargeSchedule, Frequency, Month, PaymentMethod,
};

const MAX_OPEN: i64 = 500;

macro_rules! charge_columns {
    () => {
        "id, workspace_id, book_id, name, payment_method, card_id, amount_cents, frequency, \
         due_month, due_day, notice_day, category_id, subcategory_id, responsible_id, is_active, \
         notify, starts_on, paid_until, ended_on, external_reference, version, enters_on_due, \
         enters_from"
    };
}

pub struct PostgresChargeRepository {
    pool: PgPool,
}

impl PostgresChargeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ChargeRow {
    id: Uuid,
    workspace_id: Uuid,
    book_id: Uuid,
    name: String,
    payment_method: String,
    card_id: Option<Uuid>,
    amount_cents: i64,
    frequency: String,
    due_month: Option<i16>,
    due_day: i16,
    notice_day: i16,
    category_id: Uuid,
    subcategory_id: Option<Uuid>,
    responsible_id: Uuid,
    is_active: bool,
    notify: bool,
    starts_on: Date,
    paid_until: Option<Date>,
    ended_on: Option<Date>,
    external_reference: Option<String>,
    version: i32,
    enters_on_due: bool,
    enters_from: Option<Date>,
}

impl TryFrom<ChargeRow> for RecurringCharge {
    type Error = UseCaseError;

    fn try_from(row: ChargeRow) -> Result<Self, Self::Error> {
        let data = ChargeData {
            name: row.name,
            payment_method: PaymentMethod::parse(&row.payment_method)?,
            card_id: row.card_id,
            amount: Amount::new("amount", row.amount_cents)?,
            schedule: ChargeSchedule::new(
                Frequency::parse(&row.frequency)?,
                row.due_month.and_then(|month| u8::try_from(month).ok()),
                BillingDay::new("due_day", row.due_day.into())?,
                BillingDay::new("notice_day", row.notice_day.into())?,
            )?,
            category_id: row.category_id,
            subcategory_id: row.subcategory_id,
            responsible_id: row.responsible_id,
            is_active: row.is_active,
            notify: row.notify,
            starts_on: row.starts_on,
            paid_until: row.paid_until,
            ended_on: row.ended_on,
            external_reference: row.external_reference,
            enters_on_due: row.enters_on_due,
            enters_from: row.enters_from,
        };
        Ok(Self::restore(
            row.id,
            row.workspace_id,
            row.book_id,
            data,
            row.version,
            false,
        ))
    }
}

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    charge_id: Uuid,
    due_date: Date,
    previous_paid_until: Option<Date>,
    entry_id: Uuid,
}

fn references(charge: &RecurringCharge) -> impl Iterator<Item = Reference> {
    let data = charge.data();
    [
        Some(Reference::Book(charge.book_id())),
        Some(Reference::Category(data.category_id)),
        data.subcategory_id.map(Reference::Subcategory),
        data.card_id.map(Reference::Card),
    ]
    .into_iter()
    .flatten()
}

fn new_references(change: &ChargeChange) -> Vec<Reference> {
    let known: Vec<Reference> = references(&change.before).collect();
    references(&change.after)
        .filter(|reference| matches!(reference, Reference::Book(_)) || !known.contains(reference))
        .collect()
}

fn changed_meanwhile(error: sqlx::Error) -> UseCaseError {
    let constraint = error
        .as_database_error()
        .and_then(|error| error.constraint());
    match constraint {
        Some("recurring_charges_category_fkey" | "charge_payments_cycle_key") => {
            UseCaseError::Conflict("recurring charge".into())
        }
        _ => error.into(),
    }
}

async fn insert(conn: &mut PgConnection, charge: &RecurringCharge) -> Result<(), UseCaseError> {
    let data = charge.data();
    sqlx::query(concat!(
        "INSERT INTO finance.recurring_charges (",
        charge_columns!(),
        ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, \
         $18, $19, $20, $21, $22, $23)"
    ))
    .bind(charge.id())
    .bind(charge.workspace_id())
    .bind(charge.book_id())
    .bind(&data.name)
    .bind(data.payment_method.as_str())
    .bind(data.card_id)
    .bind(data.amount.cents())
    .bind(data.schedule.frequency().as_str())
    .bind(data.schedule.due_month().map(i16::from))
    .bind(i16::from(data.schedule.due_day().get()))
    .bind(i16::from(data.schedule.notice_day().get()))
    .bind(data.category_id)
    .bind(data.subcategory_id)
    .bind(data.responsible_id)
    .bind(data.is_active)
    .bind(data.notify)
    .bind(data.starts_on)
    .bind(data.paid_until)
    .bind(data.ended_on)
    .bind(&data.external_reference)
    .bind(charge.version())
    .bind(data.enters_on_due)
    .bind(data.enters_from)
    .execute(conn)
    .await
    .map_err(changed_meanwhile)?;
    Ok(())
}

async fn update(conn: &mut PgConnection, change: &ChargeChange) -> Result<(), UseCaseError> {
    let (before, after) = (&change.before, &change.after);
    let data = after.data();
    let updated = sqlx::query(
        "UPDATE finance.recurring_charges SET name = $5, payment_method = $6, card_id = $7, \
         amount_cents = $8, frequency = $9, due_month = $10, due_day = $11, notice_day = $12, \
         category_id = $13, subcategory_id = $14, responsible_id = $15, is_active = $16, \
         notify = $17, starts_on = $18, paid_until = $19, ended_on = $20, version = $21, \
         enters_on_due = $22, enters_from = $23, updated_at = now() \
         WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4",
    )
    .bind(before.workspace_id())
    .bind(before.book_id())
    .bind(before.id())
    .bind(before.version())
    .bind(&data.name)
    .bind(data.payment_method.as_str())
    .bind(data.card_id)
    .bind(data.amount.cents())
    .bind(data.schedule.frequency().as_str())
    .bind(data.schedule.due_month().map(i16::from))
    .bind(i16::from(data.schedule.due_day().get()))
    .bind(i16::from(data.schedule.notice_day().get()))
    .bind(data.category_id)
    .bind(data.subcategory_id)
    .bind(data.responsible_id)
    .bind(data.is_active)
    .bind(data.notify)
    .bind(data.starts_on)
    .bind(data.paid_until)
    .bind(data.ended_on)
    .bind(after.version())
    .bind(data.enters_on_due)
    .bind(data.enters_from)
    .execute(conn)
    .await
    .map_err(changed_meanwhile)?;
    ensure_written(updated.rows_affected())
}

async fn write_payment(
    conn: &mut PgConnection,
    charge: &RecurringCharge,
    change: &PaymentChange,
) -> Result<(), UseCaseError> {
    let written = match change {
        PaymentChange::Waiting => return Ok(()),
        PaymentChange::Recorded(payment, _) => {
            sqlx::query(
                "INSERT INTO finance.charge_payments (id, workspace_id, book_id, charge_id, \
                 due_date, previous_paid_until, entry_id) VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(payment.id)
            .bind(charge.workspace_id())
            .bind(charge.book_id())
            .bind(charge.id())
            .bind(payment.due_date)
            .bind(payment.previous_paid_until)
            .bind(payment.entry_id)
            .execute(conn)
            .await
        }
        PaymentChange::Undone(payment) => {
            sqlx::query(
                "UPDATE finance.charge_payments SET deleted_at = now() WHERE workspace_id = $1 \
                 AND book_id = $2 AND charge_id = $3 AND id = $4 AND deleted_at IS NULL",
            )
            .bind(charge.workspace_id())
            .bind(charge.book_id())
            .bind(charge.id())
            .bind(payment.id)
            .execute(conn)
            .await
        }
    };
    ensure_written(written.map_err(changed_meanwhile)?.rows_affected())
}

fn ensure_written(rows: u64) -> Result<(), UseCaseError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("recurring charge".into()))
    }
}

#[async_trait]
impl ChargeRepository for PostgresChargeRepository {
    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT record_ids[1] FROM finance.actions \
             WHERE workspace_id = $1 AND user_id = $2 AND operation = $3 AND id = $4",
        )
        .bind(action.workspace_id)
        .bind(action.user_id)
        .bind(action.operation)
        .bind(action.id)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<RecurringCharge>, UseCaseError> {
        sqlx::query_as::<_, ChargeRow>(concat!(
            "SELECT ",
            charge_columns!(),
            " FROM finance.recurring_charges WHERE workspace_id = $1 AND book_id = ANY ($2) \
             ORDER BY id"
        ))
        .bind(workspace_id)
        .bind(book_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RecurringCharge>, UseCaseError> {
        sqlx::query_as::<_, ChargeRow>(concat!(
            "SELECT ",
            charge_columns!(),
            " FROM finance.recurring_charges WHERE workspace_id = $1 AND book_id = $2 AND id = $3"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn last_payments(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        charge_id: Uuid,
        limit: u32,
    ) -> Result<Vec<ChargePayment>, UseCaseError> {
        let rows: Vec<PaymentRow> = sqlx::query_as(
            "SELECT id, charge_id, due_date, previous_paid_until, entry_id \
             FROM finance.charge_payments WHERE workspace_id = $1 AND book_id = $2 \
             AND charge_id = $3 AND deleted_at IS NULL ORDER BY due_date DESC, id LIMIT $4",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(charge_id)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| ChargePayment {
                id: row.id,
                charge_id: row.charge_id,
                due_date: row.due_date,
                previous_paid_until: row.previous_paid_until,
                entry_id: row.entry_id,
            })
            .collect())
    }

    async fn create(
        &self,
        charge: &RecurringCharge,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if let Some(previous) = claim_action(&mut tx, action, &[charge.id()]).await? {
            return previous
                .first()
                .copied()
                .ok_or(UseCaseError::NotFound("charge"));
        }
        hold_references(&mut tx, charge.workspace_id(), references(charge)).await?;
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.recurring_charges \
             WHERE workspace_id = $1 AND book_id = $2 AND ended_on IS NULL",
        )
        .bind(charge.workspace_id())
        .bind(charge.book_id())
        .fetch_one(&mut *tx)
        .await?;
        if open >= MAX_OPEN {
            return Err(UseCaseError::Refused(
                "Este livro já tem 500 cobranças em aberto. Encerre alguma antes de incluir outra."
                    .into(),
            ));
        }
        insert(&mut tx, charge).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(charge.id())
    }

    async fn save(&self, change: &ChargeChange) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let workspace_id = change.before.workspace_id();
        if let Some((PaymentChange::Recorded(payment, Some(action)), _)) = &change.payment {
            // Waits for the same payment being saved now, and then says that something changed.
            let previous = claim_action(&mut tx, action, &[payment.entry_id]).await?;
            if previous.is_some() {
                return Err(UseCaseError::Conflict("recurring charge".into()));
            }
        }
        hold_references(&mut tx, workspace_id, new_references(change)).await?;
        if let Some((_, batch)) = &change.payment {
            write_entries(&mut tx, batch).await?;
        }
        update(&mut tx, change).await?;
        if let Some((payment, _)) = &change.payment {
            write_payment(&mut tx, &change.before, payment).await?;
        }
        if let Some(event) = &change.event {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn waiting(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        charge_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
             AND origin = 'charge' AND origin_id = ANY ($3) AND status = 'pending' \
             AND card_id IS NULL AND deleted_at IS NULL ORDER BY entry_date, id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(charge_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn has_equal_expense(
        &self,
        charge: &RecurringCharge,
        due_date: Date,
    ) -> Result<bool, UseCaseError> {
        let (month, data) = (Month::of(due_date), charge.data());
        let from = due_date.saturating_sub(Duration::days(PAYMENT_DAYS));
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.entries WHERE workspace_id = $1 \
             AND book_id = $2 AND entry_date BETWEEN $3 AND $4 AND amount_cents = $5 \
             AND card_id IS NOT DISTINCT FROM $6 AND entry_group = 'expense' \
             AND origin IN ('manual', 'statement') AND status <> 'cancelled' \
             AND deleted_at IS NULL)",
        )
        .bind(charge.workspace_id())
        .bind(charge.book_id())
        .bind(from.min(month.first_day()))
        .bind(month.last_day())
        .bind(data.amount.cents())
        .bind(data.card_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn workspaces_with_entering(&self, today: Date) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT workspace_id FROM finance.recurring_charges \
             WHERE enters_on_due AND is_active AND ended_on IS NULL AND enters_from <= $1 \
             ORDER BY workspace_id",
        )
        .bind(today)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn workspaces_with_notices(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT workspace_id FROM finance.recurring_charges \
             WHERE is_active AND notify AND ended_on IS NULL ORDER BY workspace_id",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    async fn claim_email(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO finance.charge_emails AS email \
             (id, workspace_id, user_id, day, attempts, next_attempt_at) \
             VALUES ($1, $2, $3, $4, 1, $5 + interval '5 minutes') \
             ON CONFLICT (workspace_id, user_id, day) DO UPDATE \
             SET attempts = email.attempts + 1, next_attempt_at = $5 + \
             least(interval '5 minutes' * power(2, least(email.attempts, 4)), interval '1 hour') \
             WHERE email.sent_at IS NULL AND email.next_attempt_at <= $5 RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(user_id)
        .bind(day)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn email_sent(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE finance.charge_emails SET sent_at = $3 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn clear_emails(&self, before: Date) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM finance.charge_emails WHERE day < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
