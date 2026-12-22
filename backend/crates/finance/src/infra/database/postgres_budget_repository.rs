use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::references::{Reference, hold_references};
use crate::application::repositories::traits::BudgetRepository;
use crate::enterprise::entities::{Budget, BudgetData, CategorySpending, Totals};
use crate::enterprise::value_objects::{Amount, Month};

pub struct PostgresBudgetRepository {
    pool: PgPool,
}

impl PostgresBudgetRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn write(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
        references: &[Reference],
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold_references(&mut tx, before.workspace_id(), references.iter().copied()).await?;
        let updated = sqlx::query(
            "UPDATE finance.budgets \
             SET external_reference = $5, version = $6, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(before.version())
        .bind(&after.data().external_reference)
        .bind(after.version())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict());
        }
        sqlx::query(
            "DELETE FROM finance.budget_amounts \
             WHERE workspace_id = $1 AND book_id = $2 AND budget_id = $3",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .execute(&mut *tx)
        .await?;
        insert_amounts(&mut tx, after).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[derive(sqlx::FromRow)]
struct BudgetRow {
    id: Uuid,
    category_id: Uuid,
    external_reference: Option<String>,
    version: i32,
    starts: Vec<Date>,
    amounts: Vec<Option<i64>>,
}

impl BudgetRow {
    fn budget(self, workspace_id: Uuid, book_id: Uuid) -> Result<Budget, UseCaseError> {
        let amounts = self.starts.into_iter().zip(self.amounts);
        let data = BudgetData {
            category_id: self.category_id,
            external_reference: self.external_reference,
            amounts: amounts
                .map(|(start, cents)| {
                    let amount = cents
                        .map(|cents| Amount::new("amount", cents))
                        .transpose()?;
                    Ok((Month::of(start), amount))
                })
                .collect::<Result<_, UseCaseError>>()?,
        };
        Ok(Budget::restore(
            self.id,
            workspace_id,
            book_id,
            data,
            self.version,
            false,
        ))
    }
}

#[derive(sqlx::FromRow)]
struct SpendingRow {
    category_id: Uuid,
    name: String,
    is_category_removed: bool,
    counted: i64,
    settled: i64,
}

fn conflict() -> UseCaseError {
    UseCaseError::Conflict("budget".into())
}

fn group_changed_meanwhile(error: sqlx::Error) -> UseCaseError {
    let constraint = error
        .as_database_error()
        .and_then(|error| error.constraint());
    if constraint == Some("budgets_category_fkey") {
        return conflict();
    }
    error.into()
}

async fn insert_amounts(conn: &mut PgConnection, budget: &Budget) -> Result<(), UseCaseError> {
    let amounts = &budget.data().amounts;
    let starts: Vec<Date> = amounts.keys().map(|month| month.first_day()).collect();
    let cents: Vec<Option<i64>> = amounts
        .values()
        .map(|amount| amount.map(Amount::cents))
        .collect();
    sqlx::query(
        "INSERT INTO finance.budget_amounts \
         (workspace_id, book_id, budget_id, starts_on, amount_cents) \
         SELECT $1, $2, $3, starts_on, amount_cents \
         FROM unnest($4::date[], $5::bigint[]) AS amounts (starts_on, amount_cents)",
    )
    .bind(budget.workspace_id())
    .bind(budget.book_id())
    .bind(budget.id())
    .bind(starts)
    .bind(cents)
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl BudgetRepository for PostgresBudgetRepository {
    async fn list(&self, workspace_id: Uuid, book_id: Uuid) -> Result<Vec<Budget>, UseCaseError> {
        sqlx::query_as::<_, BudgetRow>(
            "SELECT b.id, b.category_id, b.external_reference, b.version, \
             coalesce(array_agg(a.starts_on ORDER BY a.starts_on) \
             FILTER (WHERE a.budget_id IS NOT NULL), '{}') AS starts, \
             coalesce(array_agg(a.amount_cents ORDER BY a.starts_on) \
             FILTER (WHERE a.budget_id IS NOT NULL), '{}') AS amounts \
             FROM finance.budgets b \
             LEFT JOIN finance.budget_amounts a \
             ON a.workspace_id = b.workspace_id AND a.book_id = b.book_id AND a.budget_id = b.id \
             WHERE b.workspace_id = $1 AND b.book_id = $2 \
             GROUP BY b.id ORDER BY b.id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| row.budget(workspace_id, book_id))
        .collect()
    }

    async fn spending(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        month: Month,
    ) -> Result<Vec<CategorySpending>, UseCaseError> {
        let rows = sqlx::query_as::<_, SpendingRow>(
            "SELECT c.id AS category_id, c.name, c.deleted_at IS NOT NULL AS is_category_removed, \
             coalesce(sum(e.amount_cents), 0)::bigint AS counted, \
             coalesce(sum(e.amount_cents) FILTER (WHERE e.status = 'settled'), 0)::bigint \
             AS settled \
             FROM finance.categories c \
             LEFT JOIN finance.entries e \
             ON e.workspace_id = c.workspace_id AND e.book_id = c.book_id \
             AND e.category_id = c.id AND e.deleted_at IS NULL AND e.status <> 'cancelled' \
             AND e.entry_date BETWEEN $3 AND $4 \
             WHERE c.workspace_id = $1 AND c.book_id = $2 AND c.entry_group = 'expense' \
             GROUP BY c.id ORDER BY c.id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(month.first_day())
        .bind(month.last_day())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| CategorySpending {
                category_id: row.category_id,
                name: row.name,
                is_category_removed: row.is_category_removed,
                totals: Totals {
                    counted: row.counted,
                    settled: row.settled,
                },
            })
            .collect())
    }

    async fn create(&self, budget: &Budget, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let references = [
            Reference::Book(budget.book_id()),
            Reference::Category(budget.data().category_id),
        ];
        hold_references(&mut tx, budget.workspace_id(), references).await?;
        let created = sqlx::query(
            "INSERT INTO finance.budgets \
             (id, workspace_id, book_id, category_id, external_reference, version) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (category_id) DO NOTHING",
        )
        .bind(budget.id())
        .bind(budget.workspace_id())
        .bind(budget.book_id())
        .bind(budget.data().category_id)
        .bind(&budget.data().external_reference)
        .bind(budget.version())
        .execute(&mut *tx)
        .await
        .map_err(group_changed_meanwhile)?;
        if created.rows_affected() != 1 {
            return Err(conflict());
        }
        insert_amounts(&mut tx, budget).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn define_again(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let references = [
            Reference::Book(before.book_id()),
            Reference::Category(before.data().category_id),
        ];
        self.write(before, after, event, &references).await
    }

    async fn update(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let references = [Reference::Book(before.book_id())];
        self.write(before, after, event, &references).await
    }
}

#[cfg(test)]
mod tests;
