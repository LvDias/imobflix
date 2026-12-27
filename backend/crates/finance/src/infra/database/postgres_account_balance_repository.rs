use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use time::Date;
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns};
use super::references::{Reference, hold_references};
use crate::application::action::Action;
use crate::application::repositories::traits::{
    AccountBalanceRepository, AccountPosition, BALANCES_SHOWN, BalanceComparison, CANDIDATES_SHOWN,
    Candidate,
};
use crate::enterprise::entities::{
    AccountBalance, AccountBalanceData, AccountMove, AccountMoveData, AccountMovement,
};
use crate::enterprise::value_objects::{Amount, CandidateReason, EntryGroup};

pub struct PostgresAccountBalanceRepository {
    pool: PgPool,
}

macro_rules! changed_after_the_balance {
    () => {
        "entry_date <= base.balance_on AND CASE WHEN status = 'settled' AND deleted_at IS NULL \
         THEN greatest(created_at, account_changed_at) > base.typed_at \
         ELSE created_at <= base.typed_at AND account_changed_at > base.typed_at END"
    };
}

/// Of a payment of an invoice or a movement, which are recorded and removed, never changed.
macro_rules! recorded_or_removed_after_the_balance {
    () => {
        "CASE WHEN deleted_at IS NULL THEN created_at > base.typed_at \
         ELSE created_at <= base.typed_at AND deleted_at > base.typed_at END"
    };
}

macro_rules! signed_cents {
    () => {
        "CASE WHEN entry_group = ANY ($4) THEN amount_cents ELSE -amount_cents END"
    };
}

const POSITIONS: &str = concat!(
    "SELECT base.id, base.account_id, base.balance_on, base.amount_cents, base.version, \
     movement.*, (SELECT count(*) FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
     AND entries.account_id = base.account_id AND ",
    changed_after_the_balance!(),
    ") + (SELECT count(*) FROM finance.invoice_payments WHERE workspace_id = $1 AND book_id = $2 \
     AND invoice_payments.account_id = base.account_id AND paid_on <= base.balance_on AND ",
    recorded_or_removed_after_the_balance!(),
    ") + (SELECT count(*) FROM finance.account_moves WHERE workspace_id = $1 AND book_id = $2 \
     AND base.account_id IN (from_account_id, to_account_id) AND moved_on <= base.balance_on AND ",
    recorded_or_removed_after_the_balance!(),
    ") AS changed_before, base.typed_at FROM (SELECT DISTINCT ON (account_id) id, account_id, \
     balance_on, amount_cents, version, updated_at AS typed_at FROM finance.account_balances \
     WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL AND balance_on <= $5 \
     AND ($6::uuid IS NULL OR account_id = $6) ORDER BY account_id, balance_on DESC) AS base \
     CROSS JOIN LATERAL (SELECT \
     coalesce(sum(cents) FILTER (WHERE kind = 'entry' AND cents > 0), 0)::bigint AS entries_in, \
     coalesce(-sum(cents) FILTER (WHERE kind = 'entry' AND cents < 0), 0)::bigint AS entries_out, \
     coalesce(-sum(cents) FILTER (WHERE kind = 'invoice'), 0)::bigint AS invoices, \
     coalesce(sum(cents) FILTER (WHERE kind = 'move' AND cents > 0), 0)::bigint AS moves_in, \
     coalesce(-sum(cents) FILTER (WHERE kind = 'move' AND cents < 0), 0)::bigint AS moves_out \
     FROM (SELECT 'entry' AS kind, ",
    signed_cents!(),
    " AS cents FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
     AND entries.account_id = base.account_id AND status = 'settled' AND deleted_at IS NULL \
     AND entry_date > base.balance_on AND entry_date <= $3 \
     UNION ALL SELECT 'invoice', -paid.amount_cents FROM finance.invoice_payments AS payment \
     JOIN finance.entries AS paid ON paid.workspace_id = payment.workspace_id \
     AND paid.invoice_payment_id = payment.id AND paid.deleted_at IS NULL \
     WHERE payment.workspace_id = $1 AND payment.book_id = $2 \
     AND payment.account_id = base.account_id AND payment.deleted_at IS NULL \
     AND payment.paid_on > base.balance_on AND payment.paid_on <= $3 \
     UNION ALL SELECT 'move', CASE WHEN moved.to_account_id = base.account_id \
     THEN moved.amount_cents ELSE -moved.amount_cents END FROM finance.account_moves AS moved \
     WHERE moved.workspace_id = $1 AND moved.book_id = $2 AND moved.deleted_at IS NULL \
     AND base.account_id IN (moved.from_account_id, moved.to_account_id) \
     AND moved.moved_on > base.balance_on AND moved.moved_on <= $3) AS counted) AS movement"
);

const CANDIDATES: &str = concat!(
    "SELECT ",
    entry_columns!(),
    ", reason, is_removed, count(*) OVER () AS total, \
     (reason = 'same_amount' OR signed_cents = $6) AS matches_difference \
     FROM (SELECT entries.*, ",
    signed_cents!(),
    " AS signed_cents, deleted_at IS NOT NULL AS is_removed, CASE \
     WHEN deleted_at IS NULL AND status = 'pending' THEN 'pending' \
     WHEN deleted_at IS NULL AND status = 'settled' AND account_id IS NULL \
     AND entry_date > base.balance_on THEN 'without_account' \
     WHEN deleted_at IS NULL AND status = 'settled' AND account_id = $5 \
     AND entry_date > base.balance_on AND ",
    signed_cents!(),
    " = -$6 THEN 'same_amount' WHEN account_id = $5 AND ",
    changed_after_the_balance!(),
    " THEN 'changed_before' END AS reason FROM finance.entries \
     CROSS JOIN (SELECT $7::date AS balance_on, $8::timestamptz AS typed_at) AS base \
     WHERE workspace_id = $1 AND book_id = $2 AND entry_date <= $3 AND card_id IS NULL \
     AND (account_id = $5 OR account_id IS NULL)) AS found WHERE reason IS NOT NULL \
     ORDER BY matches_difference DESC, reason = 'changed_before', entry_date DESC, id DESC \
     LIMIT $9"
);

#[derive(sqlx::FromRow)]
struct BalanceRow {
    id: Uuid,
    account_id: Uuid,
    balance_on: Date,
    amount_cents: i64,
    version: i32,
}

impl BalanceRow {
    fn of(self, workspace_id: Uuid, book_id: Uuid) -> AccountBalance {
        let data = AccountBalanceData {
            account_id: self.account_id,
            date: self.balance_on,
            amount_cents: self.amount_cents,
        };
        AccountBalance::restore(self.id, workspace_id, book_id, data, self.version, false)
    }
}

#[derive(sqlx::FromRow)]
struct PositionRow {
    #[sqlx(flatten)]
    base: BalanceRow,
    typed_at: time::OffsetDateTime,
    entries_in: i64,
    entries_out: i64,
    invoices: i64,
    moves_in: i64,
    moves_out: i64,
    changed_before: i64,
}

impl PositionRow {
    fn movement(&self) -> AccountMovement {
        AccountMovement {
            entries_in: self.entries_in,
            entries_out: self.entries_out,
            invoices: self.invoices,
            moves_in: self.moves_in,
            moves_out: self.moves_out,
        }
    }
}

#[derive(sqlx::FromRow)]
struct CandidateRow {
    #[sqlx(flatten)]
    entry: EntryRow,
    reason: String,
    is_removed: bool,
    matches_difference: bool,
    total: i64,
}

#[derive(sqlx::FromRow)]
struct MoveRow {
    id: Uuid,
    from_account_id: Uuid,
    to_account_id: Uuid,
    moved_on: Date,
    amount_cents: i64,
}

impl MoveRow {
    fn of(self, workspace_id: Uuid, book_id: Uuid) -> Result<AccountMove, UseCaseError> {
        let data = AccountMoveData {
            from_account_id: self.from_account_id,
            to_account_id: self.to_account_id,
            date: self.moved_on,
            amount: Amount::new("amount", self.amount_cents)?,
        };
        Ok(AccountMove::restore(
            self.id,
            workspace_id,
            book_id,
            data,
            1,
            false,
        ))
    }
}

fn conflict() -> UseCaseError {
    UseCaseError::Conflict("account balance".into())
}

async fn finish(
    mut tx: Transaction<'static, Postgres>,
    rows_affected: u64,
    event: &OutboxEvent,
) -> Result<(), UseCaseError> {
    if rows_affected != 1 {
        return Err(conflict());
    }
    outbox::publish(&mut tx, event).await?;
    tx.commit().await?;
    Ok(())
}

impl PostgresAccountBalanceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn reading(&self) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        Ok(self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?)
    }

    async fn begin(
        &self,
        balance: &AccountBalance,
    ) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let references = [
            Reference::Book(balance.book_id()),
            Reference::Account(balance.data().account_id),
        ];
        hold_references(&mut tx, balance.workspace_id(), references).await?;
        Ok(tx)
    }
}

/// From the newest balance up to `base_until`, what moved until `today`.
async fn positions(
    tx: &mut Transaction<'static, Postgres>,
    (workspace_id, book_id): (Uuid, Uuid),
    today: Date,
    base_until: Date,
    account_id: Option<Uuid>,
) -> Result<Vec<PositionRow>, UseCaseError> {
    Ok(sqlx::query_as::<_, PositionRow>(POSITIONS)
        .bind(workspace_id)
        .bind(book_id)
        .bind(today)
        .bind(groups_that_bring_money())
        .bind(base_until)
        .bind(account_id)
        .fetch_all(&mut **tx)
        .await?)
}

fn groups_that_bring_money() -> Vec<&'static str> {
    EntryGroup::ALL
        .iter()
        .filter(|group| group.brings_money_in())
        .map(|group| group.as_str())
        .collect()
}

#[async_trait]
impl AccountBalanceRepository for PostgresAccountBalanceRepository {
    async fn positions(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        today: Date,
    ) -> Result<(Vec<AccountBalance>, Vec<AccountPosition>), UseCaseError> {
        let mut tx = self.reading().await?;
        let typed = sqlx::query_as::<_, BalanceRow>(
            "SELECT id, account_id, balance_on, amount_cents, version FROM (SELECT *, \
             row_number() OVER (PARTITION BY account_id ORDER BY balance_on DESC) AS place \
             FROM finance.account_balances WHERE workspace_id = $1 AND book_id = $2 \
             AND deleted_at IS NULL) AS typed WHERE place <= $3 \
             ORDER BY account_id, balance_on DESC",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(BALANCES_SHOWN)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| row.of(workspace_id, book_id))
        .collect();
        let found = positions(&mut tx, (workspace_id, book_id), today, today, None)
            .await?
            .into_iter()
            .map(|row| AccountPosition {
                movement: row.movement(),
                changed_before: row.changed_before,
                base: row.base.of(workspace_id, book_id),
            })
            .collect();
        tx.commit().await?;
        Ok((typed, found))
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        account_id: Uuid,
        date: Date,
    ) -> Result<Option<AccountBalance>, UseCaseError> {
        let row = sqlx::query_as::<_, BalanceRow>(
            "SELECT id, account_id, balance_on, amount_cents, version \
             FROM finance.account_balances WHERE workspace_id = $1 AND book_id = $2 \
             AND account_id = $3 AND balance_on = $4 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(account_id)
        .bind(date)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| row.of(workspace_id, book_id)))
    }

    async fn create(
        &self,
        balance: &AccountBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(balance).await?;
        let created = sqlx::query(
            "INSERT INTO finance.account_balances \
             (id, workspace_id, book_id, account_id, balance_on, amount_cents, version) \
             SELECT $1, $2, $3, $4, $5, $6, coalesce(max(version), 0) + 1 \
             FROM finance.account_balances WHERE workspace_id = $2 AND book_id = $3 \
             AND account_id = $4 AND balance_on = $5 \
             ON CONFLICT (account_id, balance_on) WHERE deleted_at IS NULL DO NOTHING",
        )
        .bind(balance.id())
        .bind(balance.workspace_id())
        .bind(balance.book_id())
        .bind(balance.data().account_id)
        .bind(balance.data().date)
        .bind(balance.data().amount_cents)
        .execute(&mut *tx)
        .await?;
        finish(tx, created.rows_affected(), event).await
    }

    async fn update(
        &self,
        before: &AccountBalance,
        after: &AccountBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(before).await?;
        let updated = sqlx::query(
            "UPDATE finance.account_balances \
             SET amount_cents = $5, version = $6, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.data().amount_cents)
        .bind(after.version())
        .execute(&mut *tx)
        .await?;
        finish(tx, updated.rows_affected(), event).await
    }

    async fn remove(
        &self,
        balance: &AccountBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(balance).await?;
        let removed = sqlx::query(
            "UPDATE finance.account_balances SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
        )
        .bind(balance.workspace_id())
        .bind(balance.book_id())
        .bind(balance.id())
        .bind(balance.version())
        .execute(&mut *tx)
        .await?;
        finish(tx, removed.rows_affected(), event).await
    }

    async fn compare(
        &self,
        stated: &AccountBalance,
    ) -> Result<Option<BalanceComparison>, UseCaseError> {
        let of_book = (stated.workspace_id(), stated.book_id());
        let AccountBalanceData {
            account_id, date, ..
        } = *stated.data();
        let Some(day_before) = date.previous_day() else {
            return Ok(None);
        };
        let mut tx = self.reading().await?;
        let mut found = positions(&mut tx, of_book, date, day_before, Some(account_id)).await?;
        let Some(row) = found.pop() else {
            return Ok(None);
        };
        let movement = row.movement();
        let difference = stated.data().amount_cents - movement.after(row.base.amount_cents);
        let rows = if difference == 0 {
            Vec::new()
        } else {
            sqlx::query_as::<_, CandidateRow>(CANDIDATES)
                .bind(of_book.0)
                .bind(of_book.1)
                .bind(date)
                .bind(groups_that_bring_money())
                .bind(account_id)
                .bind(difference)
                .bind(row.base.balance_on)
                .bind(row.typed_at)
                .bind(CANDIDATES_SHOWN)
                .fetch_all(&mut *tx)
                .await?
        };
        tx.commit().await?;
        Ok(Some(BalanceComparison {
            base: row.base.of(of_book.0, of_book.1),
            movement,
            candidates_total: rows.first().map_or(0, |row| row.total),
            candidates: rows
                .into_iter()
                .map(|row| {
                    Ok(Candidate {
                        entry: row.entry.try_into()?,
                        reason: CandidateReason::parse(&row.reason)?,
                        matches_difference: row.matches_difference,
                        is_removed: row.is_removed,
                    })
                })
                .collect::<Result<_, UseCaseError>>()?,
        }))
    }

    async fn moves(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AccountMove>, u64), UseCaseError> {
        let mut tx = self.reading().await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.account_moves \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_one(&mut *tx)
        .await?;
        let rows = sqlx::query_as::<_, MoveRow>(
            "SELECT id, from_account_id, to_account_id, moved_on, amount_cents \
             FROM finance.account_moves \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL \
             ORDER BY moved_on DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let moves = rows
            .into_iter()
            .map(|row| row.of(workspace_id, book_id))
            .collect::<Result<_, _>>()?;
        Ok((moves, total.unsigned_abs()))
    }

    async fn find_move(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountMove>, UseCaseError> {
        sqlx::query_as::<_, MoveRow>(
            "SELECT id, from_account_id, to_account_id, moved_on, amount_cents \
             FROM finance.account_moves \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(|row| row.of(workspace_id, book_id))
        .transpose()
    }

    async fn create_move(
        &self,
        new: &AccountMove,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if let Some(previous) = claim_action(&mut tx, action, &[new.id()]).await? {
            return previous
                .first()
                .copied()
                .ok_or(UseCaseError::NotFound("account move"));
        }
        let data = new.data();
        let references = [
            Reference::Book(new.book_id()),
            Reference::Account(data.from_account_id),
            Reference::Account(data.to_account_id),
        ];
        hold_references(&mut tx, new.workspace_id(), references).await?;
        let created = sqlx::query(
            "INSERT INTO finance.account_moves (id, workspace_id, book_id, from_account_id, \
             to_account_id, moved_on, amount_cents) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(new.id())
        .bind(new.workspace_id())
        .bind(new.book_id())
        .bind(data.from_account_id)
        .bind(data.to_account_id)
        .bind(data.date)
        .bind(data.amount.cents())
        .execute(&mut *tx)
        .await?;
        finish(tx, created.rows_affected(), event).await?;
        Ok(new.id())
    }

    async fn remove_move(
        &self,
        removed: &AccountMove,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(removed.book_id());
        hold_references(&mut tx, removed.workspace_id(), [book]).await?;
        let done = sqlx::query(
            "UPDATE finance.account_moves SET deleted_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND deleted_at IS NULL",
        )
        .bind(removed.workspace_id())
        .bind(removed.book_id())
        .bind(removed.id())
        .execute(&mut *tx)
        .await?;
        finish(tx, done.rows_affected(), event).await
    }
}

#[cfg(test)]
mod tests;
