use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use time::Date;
use uuid::Uuid;

use super::references::{Reference, hold_references};
use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::{
    BookResults, MonthTotal, OpeningBalance, OpeningBalanceData, Totals,
};
use crate::enterprise::value_objects::{EntryGroup, Month};

pub struct PostgresReportRepository {
    pool: PgPool,
}

impl PostgresReportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn begin(
        &self,
        opening: &OpeningBalance,
    ) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(opening.book_id());
        hold_references(&mut tx, opening.workspace_id(), [book]).await?;
        Ok(tx)
    }
}

#[derive(sqlx::FromRow)]
struct OpeningRow {
    id: Uuid,
    year: i16,
    amount_cents: i64,
    version: i32,
}

#[derive(sqlx::FromRow)]
struct TotalRow {
    month: Date,
    category_id: Uuid,
    category_name: String,
    entry_group: String,
    counted: i64,
    settled: i64,
}

impl TryFrom<TotalRow> for MonthTotal {
    type Error = UseCaseError;

    fn try_from(row: TotalRow) -> Result<Self, Self::Error> {
        Ok(Self {
            month: Month::of(row.month),
            category_id: row.category_id,
            category_name: row.category_name,
            group: EntryGroup::parse(&row.entry_group)?,
            totals: Totals {
                counted: row.counted,
                settled: row.settled,
            },
        })
    }
}

fn conflict() -> UseCaseError {
    UseCaseError::Conflict("opening balance".into())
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

#[async_trait]
impl ReportRepository for PostgresReportRepository {
    async fn results(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<BookResults, UseCaseError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let opening_balances = sqlx::query_as::<_, OpeningRow>(
            "SELECT id, year, amount_cents, version FROM finance.opening_balances \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL ORDER BY year, id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| {
            let data = OpeningBalanceData {
                year: row.year.into(),
                amount_cents: row.amount_cents,
            };
            OpeningBalance::restore(row.id, workspace_id, book_id, data, row.version, false)
        })
        .collect();
        let rows = sqlx::query_as::<_, TotalRow>(
            "SELECT t.month, t.category_id, c.name AS category_name, t.entry_group, \
             t.counted, t.settled FROM ( \
             SELECT date_trunc('month', entry_date::timestamp)::date AS month, category_id, \
             entry_group, \
             coalesce(sum(amount_cents) FILTER (WHERE status <> 'cancelled'), 0)::bigint \
             AS counted, \
             coalesce(sum(amount_cents) FILTER (WHERE status = 'settled'), 0)::bigint AS settled \
             FROM finance.entries \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL \
             GROUP BY 1, 2, 3) t \
             JOIN finance.categories c \
             ON c.workspace_id = $1 AND c.book_id = $2 AND c.id = t.category_id \
             ORDER BY t.month, t.category_id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(BookResults {
            has_entries: !rows.is_empty(),
            opening_balances,
            totals: rows
                .into_iter()
                .filter(|row| row.counted > 0)
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
        })
    }

    async fn create_opening(
        &self,
        opening: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(opening).await?;
        let created = sqlx::query(
            "INSERT INTO finance.opening_balances \
             (id, workspace_id, book_id, year, amount_cents, version) \
             SELECT $1, $2, $3, $4, $5, coalesce(max(version), 0) + 1 \
             FROM finance.opening_balances \
             WHERE workspace_id = $2 AND book_id = $3 AND year = $4 \
             ON CONFLICT (book_id, year) WHERE deleted_at IS NULL DO NOTHING",
        )
        .bind(opening.id())
        .bind(opening.workspace_id())
        .bind(opening.book_id())
        .bind(opening.data().year)
        .bind(opening.data().amount_cents)
        .execute(&mut *tx)
        .await?;
        finish(tx, created.rows_affected(), event).await
    }

    async fn update_opening(
        &self,
        before: &OpeningBalance,
        after: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(before).await?;
        let updated = sqlx::query(
            "UPDATE finance.opening_balances \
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

    async fn remove_opening(
        &self,
        opening: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(opening).await?;
        let removed = sqlx::query(
            "UPDATE finance.opening_balances SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
        )
        .bind(opening.workspace_id())
        .bind(opening.book_id())
        .bind(opening.id())
        .bind(opening.version())
        .execute(&mut *tx)
        .await?;
        finish(tx, removed.rows_affected(), event).await
    }
}

#[cfg(test)]
mod tests;
