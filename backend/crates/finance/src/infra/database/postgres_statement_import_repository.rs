use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared_kernel::{UseCaseError, outbox};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use super::postgres_confirmed_import_repository::record;
use crate::application::repositories::traits::{
    OPEN_PREVIEWS_MAX, StatementConfirmation, StatementImportRepository,
};
use crate::enterprise::entities::{
    AWAITED_COMMISSION_DAYS, Entry, ImportedLine, PAYMENT_DAYS, PaidInvoice, RecordedMove,
    SIMILAR_DAYS, StatementHistory, StatementImport, StatementLine,
};
use crate::enterprise::value_objects::StatementFormat;

pub struct PostgresStatementImportRepository {
    pool: PgPool,
}

impl PostgresStatementImportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

time::serde::format_description!(stored_date, Date, "[year]-[month]-[day]");

#[derive(Serialize, Deserialize)]
struct StoredLine {
    number: usize,
    #[serde(with = "stored_date::option")]
    date: Option<Date>,
    description: String,
    cents: Option<i64>,
    bank_id: Option<String>,
    problem: Option<String>,
}

impl From<&StatementLine> for StoredLine {
    fn from(line: &StatementLine) -> Self {
        let line = line.clone();
        Self {
            number: line.number,
            date: line.date,
            description: line.description,
            cents: line.cents,
            bank_id: line.bank_id,
            problem: line.problem,
        }
    }
}

impl From<StoredLine> for StatementLine {
    fn from(line: StoredLine) -> Self {
        Self {
            number: line.number,
            date: line.date,
            description: line.description,
            cents: line.cents,
            bank_id: line.bank_id,
            problem: line.problem,
        }
    }
}

#[derive(sqlx::FromRow)]
struct StatementRow {
    id: Uuid,
    workspace_id: Uuid,
    book_id: Uuid,
    account_id: Uuid,
    user_id: Uuid,
    format: String,
    expires_at: OffsetDateTime,
    lines: Json<Vec<StoredLine>>,
}

impl TryFrom<StatementRow> for StatementImport {
    type Error = UseCaseError;

    fn try_from(row: StatementRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            workspace_id: row.workspace_id,
            book_id: row.book_id,
            account_id: row.account_id,
            user_id: row.user_id,
            format: StatementFormat::parse(&row.format)?,
            expires_at: row.expires_at,
            lines: row.lines.0.into_iter().map(Into::into).collect(),
        })
    }
}

async fn read_history(
    conn: &mut PgConnection,
    statement: &StatementImport,
) -> Result<StatementHistory, UseCaseError> {
    let (Some(near), Some(payments), Some(far)) = (
        statement.period(SIMILAR_DAYS),
        statement.period(PAYMENT_DAYS),
        statement.period(AWAITED_COMMISSION_DAYS),
    ) else {
        return Ok(StatementHistory::default());
    };
    let bank_ids: Vec<&str> = statement
        .lines
        .iter()
        .filter_map(|line| line.bank_id.as_deref())
        .collect();
    let amounts: Vec<i64> = statement
        .movements()
        .map(|movement| movement.cents.abs())
        .collect();
    // The last one of a line explains it: what it settled, or else what still waits for it, or else what was cancelled.
    let imported: Vec<(Uuid, String, Date, i64, bool)> = sqlx::query_as(
        "SELECT line.entry_id, line.bank_id, line.posted_on, line.signed_cents, \
         entry.status = 'pending' \
         FROM finance.imported_lines AS line \
         JOIN finance.entries AS entry ON entry.id = line.entry_id \
         WHERE line.workspace_id = $1 AND line.book_id = $2 AND line.account_id = $3 \
         AND line.bank_id = ANY ($4) AND entry.deleted_at IS NULL \
         ORDER BY array_position(ARRAY['cancelled', 'pending', 'settled'], entry.status), \
         line.entry_id",
    )
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .bind(&bank_ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut entries = sqlx::query_as::<_, EntryRow>(concat!(
        "SELECT ",
        entry_columns!(),
        " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
         AND (account_id = $3 OR account_id IS NULL) AND entry_date BETWEEN $7 AND $8 \
         AND (entry_date BETWEEN $4 AND $5 \
         OR (origin IN ('commission', 'commission_share') AND status = 'pending') \
         OR origin = 'rental_fee' OR (origin IN ('charge', 'loan') AND entry_date BETWEEN $9 AND $10)) \
         AND amount_cents = ANY ($6) AND status <> 'cancelled' AND card_id IS NULL \
         AND deleted_at IS NULL ORDER BY id"
    ))
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .bind(near.0)
    .bind(near.1)
    .bind(&amounts)
    .bind(far.0)
    .bind(far.1)
    .bind(payments.0)
    .bind(payments.1)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(TryInto::try_into)
    .collect::<Result<Vec<Entry>, UseCaseError>>()?;
    let waiting: Vec<Uuid> = imported
        .iter()
        .filter(|(id, .., is_pending)| {
            *is_pending && !entries.iter().any(|entry| entry.id() == *id)
        })
        .map(|(id, ..)| *id)
        .collect();
    if !waiting.is_empty() {
        entries.extend(read_waiting(conn, statement, &waiting).await?);
    }
    let invoices: Vec<(Uuid, String, Date, i64)> = sqlx::query_as(
        "SELECT payment.id, card.name, payment.paid_on, sum(entry.amount_cents)::bigint \
         FROM finance.cards AS card JOIN finance.invoice_payments AS payment \
         ON payment.workspace_id = card.workspace_id AND payment.book_id = card.book_id \
         AND payment.card_id = card.id JOIN finance.entries AS entry \
         ON entry.workspace_id = payment.workspace_id AND entry.invoice_payment_id = payment.id \
         WHERE card.workspace_id = $1 AND card.book_id = $2 AND payment.account_id = $3 \
         AND payment.paid_on BETWEEN $4 AND $5 AND payment.deleted_at IS NULL \
         AND entry.deleted_at IS NULL GROUP BY payment.id, card.name \
         HAVING sum(entry.amount_cents)::bigint = ANY ($6) ORDER BY payment.id",
    )
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .bind(near.0)
    .bind(near.1)
    .bind(&amounts)
    .fetch_all(&mut *conn)
    .await?;
    let moves: Vec<(Uuid, String, Date, i64)> = sqlx::query_as(
        "SELECT moved.id, other.name, moved.moved_on, moved.signed_cents \
         FROM (SELECT id, workspace_id, moved_on, from_account_id AS other_id, \
         amount_cents AS signed_cents FROM finance.account_moves \
         WHERE workspace_id = $1 AND book_id = $2 AND to_account_id = $3 AND deleted_at IS NULL \
         UNION ALL SELECT id, workspace_id, moved_on, to_account_id, -amount_cents \
         FROM finance.account_moves \
         WHERE workspace_id = $1 AND book_id = $2 AND from_account_id = $3 \
         AND deleted_at IS NULL) AS moved JOIN finance.accounts AS other \
         ON other.workspace_id = moved.workspace_id AND other.id = moved.other_id \
         WHERE moved.moved_on BETWEEN $4 AND $5 AND abs(moved.signed_cents) = ANY ($6) \
         ORDER BY moved.id",
    )
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .bind(near.0)
    .bind(near.1)
    .bind(&amounts)
    .fetch_all(conn)
    .await?;
    Ok(StatementHistory {
        imported: imported
            .into_iter()
            .map(|(entry_id, bank_id, date, cents, _)| ImportedLine {
                entry_id,
                bank_id,
                date,
                cents,
            })
            .collect(),
        entries,
        invoices: invoices
            .into_iter()
            .map(|(payment_id, card, paid_on, total)| PaidInvoice {
                payment_id,
                card,
                paid_on,
                total,
            })
            .collect(),
        moves: moves
            .into_iter()
            .map(|(id, other_account, date, cents)| RecordedMove {
                id,
                other_account,
                date,
                cents,
            })
            .collect(),
    })
}

/// Of any date: what came from a line of this file and waits again.
async fn read_waiting(
    conn: &mut PgConnection,
    statement: &StatementImport,
    ids: &[Uuid],
) -> Result<Vec<Entry>, UseCaseError> {
    sqlx::query_as::<_, EntryRow>(concat!(
        "SELECT ",
        entry_columns!(),
        " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
         AND (account_id = $3 OR account_id IS NULL) AND id = ANY ($4) \
         AND status = 'pending' AND card_id IS NULL AND deleted_at IS NULL ORDER BY id"
    ))
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .bind(ids)
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(TryInto::try_into)
    .collect()
}

async fn read_full_until(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT expires_at FROM finance.statement_imports \
         WHERE workspace_id = $1 AND user_id = $2 AND expires_at > $3 \
         ORDER BY expires_at DESC OFFSET $4 LIMIT 1",
    )
    .bind(workspace_id)
    .bind(user_id)
    .bind(now)
    .bind(i64::from(OPEN_PREVIEWS_MAX) - 1)
    .fetch_optional(conn)
    .await?)
}

/// Who creates or edits an entry shares its book first, so none is saved until the import ends.
pub(super) async fn hold_book(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    book_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM finance.books WHERE workspace_id = $1 AND id = $2 \
         AND deleted_at IS NULL FOR NO KEY UPDATE",
    )
    .bind(workspace_id)
    .bind(book_id)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(|| UseCaseError::Conflict("statement book".into()))
}

async fn hold_book_and_account(
    conn: &mut PgConnection,
    statement: &StatementImport,
) -> Result<(), UseCaseError> {
    hold_book(conn, statement.workspace_id, statement.book_id).await?;
    sqlx::query(
        "SELECT 1 FROM finance.accounts WHERE workspace_id = $1 AND book_id = $2 AND id = $3 \
         AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(|| UseCaseError::Conflict("statement account".into()))
}

async fn insert_imported(
    conn: &mut PgConnection,
    statement: &StatementImport,
    imported: &[ImportedLine],
) -> Result<(), UseCaseError> {
    let entry_ids: Vec<Uuid> = imported.iter().map(|line| line.entry_id).collect();
    // An entry that waited again still has the line it came from.
    sqlx::query(
        "DELETE FROM finance.imported_lines WHERE workspace_id = $1 AND entry_id = ANY ($2)",
    )
    .bind(statement.workspace_id)
    .bind(&entry_ids)
    .execute(&mut *conn)
    .await?;
    let bank_ids: Vec<&str> = imported.iter().map(|line| line.bank_id.as_str()).collect();
    let days: Vec<Date> = imported.iter().map(|line| line.date).collect();
    let cents: Vec<i64> = imported.iter().map(|line| line.cents).collect();
    sqlx::query(
        "INSERT INTO finance.imported_lines \
         (workspace_id, book_id, account_id, entry_id, bank_id, posted_on, signed_cents) \
         SELECT $1, $2, $3, * FROM unnest($4::uuid[], $5::text[], $6::date[], $7::bigint[])",
    )
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .bind(&entry_ids)
    .bind(&bank_ids)
    .bind(&days)
    .bind(&cents)
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl StatementImportRepository for PostgresStatementImportRepository {
    async fn full_until(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<OffsetDateTime>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        read_full_until(&mut conn, workspace_id, user_id, now).await
    }

    async fn create(
        &self,
        statement: &StatementImport,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let (workspace_id, user_id) = (statement.workspace_id, statement.user_id);
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(\
             hashtextextended('finance.statement_imports:' || $1 || ':' || $2, 0))",
        )
        .bind(workspace_id.to_string())
        .bind(user_id.to_string())
        .execute(&mut *tx)
        .await?;
        if let Some(until) = read_full_until(&mut tx, workspace_id, user_id, now).await? {
            return Err(UseCaseError::DailyLimitReached {
                retry_after: until - now,
            });
        }
        let lines: Vec<StoredLine> = statement.lines.iter().map(Into::into).collect();
        sqlx::query(
            "INSERT INTO finance.statement_imports \
             (id, workspace_id, book_id, account_id, user_id, format, expires_at, lines) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(statement.id)
        .bind(statement.workspace_id)
        .bind(statement.book_id)
        .bind(statement.account_id)
        .bind(statement.user_id)
        .bind(statement.format.as_str())
        .bind(statement.expires_at)
        .bind(Json(lines))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<StatementImport>, UseCaseError> {
        sqlx::query_as::<_, StatementRow>(
            "SELECT id, workspace_id, book_id, account_id, user_id, format, expires_at, lines \
             FROM finance.statement_imports WHERE workspace_id = $1 AND book_id = $2 \
             AND user_id = $3 AND id = $4 AND expires_at > $5",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(user_id)
        .bind(id)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn history(&self, statement: &StatementImport) -> Result<StatementHistory, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        read_history(&mut conn, statement).await
    }

    async fn confirm(
        &self,
        confirmation: &StatementConfirmation<'_>,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let (statement, batch) = (confirmation.statement, confirmation.batch);
        let mut tx = self.pool.begin().await?;
        let ids = batch.saved_ids();
        if let Some(previous) = claim_action(&mut tx, confirmation.action, &ids).await? {
            return Ok(previous);
        }
        let taken = sqlx::query(
            "DELETE FROM finance.statement_imports \
             WHERE workspace_id = $1 AND user_id = $2 AND id = $3 AND expires_at > $4",
        )
        .bind(statement.workspace_id)
        .bind(statement.user_id)
        .bind(statement.id)
        .bind(confirmation.now)
        .execute(&mut *tx)
        .await?;
        if taken.rows_affected() != 1 {
            return Err(UseCaseError::NotFound("statement import"));
        }
        hold_book_and_account(&mut tx, statement).await?;
        if read_history(&mut tx, statement).await? != *confirmation.known_history {
            return Err(UseCaseError::Conflict("statement import".into()));
        }
        write_entries(&mut tx, batch).await?;
        record(&mut tx, statement, batch).await?;
        insert_imported(&mut tx, statement, confirmation.imported).await?;
        outbox::publish(&mut tx, confirmation.event).await?;
        tx.commit().await?;
        Ok(ids)
    }

    async fn clean_up(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM finance.statement_imports WHERE expires_at <= $1")
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
