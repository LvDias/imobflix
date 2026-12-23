use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgPool, Postgres, Transaction};
use time::Date;
use uuid::Uuid;

use super::references::{Reference, hold_references};
use crate::application::repositories::traits::ReserveRepository;
use crate::enterprise::entities::{ReserveGoal, ReserveGoalData, ReserveMovements, ReserveWindow};

pub struct PostgresReserveRepository {
    pool: PgPool,
}

impl PostgresReserveRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn begin(
        &self,
        goal: &ReserveGoal,
    ) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(goal.book_id());
        hold_references(&mut tx, goal.workspace_id(), [book]).await?;
        Ok(tx)
    }
}

#[derive(sqlx::FromRow)]
struct GoalRow {
    id: Uuid,
    months: i16,
    version: i32,
}

#[derive(sqlx::FromRow)]
struct MovementsRow {
    invested: i64,
    redeemed: i64,
    expenses_in_window: i64,
    first_expense: Option<Date>,
}

async fn finish(
    mut tx: Transaction<'static, Postgres>,
    rows_affected: u64,
    event: &OutboxEvent,
) -> Result<(), UseCaseError> {
    if rows_affected != 1 {
        return Err(UseCaseError::Conflict("reserve goal".into()));
    }
    outbox::publish(&mut tx, event).await?;
    tx.commit().await?;
    Ok(())
}

#[async_trait]
impl ReserveRepository for PostgresReserveRepository {
    async fn goal(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Option<ReserveGoal>, UseCaseError> {
        let row = sqlx::query_as::<_, GoalRow>(
            "SELECT id, months, version FROM finance.reserve_goals \
             WHERE workspace_id = $1 AND book_id = $2",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| {
            let data = ReserveGoalData {
                months: row.months.into(),
            };
            ReserveGoal::restore(row.id, workspace_id, book_id, data, row.version, false)
        }))
    }

    async fn movements(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        window: ReserveWindow,
    ) -> Result<ReserveMovements, UseCaseError> {
        let row = sqlx::query_as::<_, MovementsRow>(
            "SELECT \
             coalesce(sum(e.amount_cents) FILTER (WHERE e.entry_group = 'investment' \
             AND c.risk = 'low' AND e.status = 'settled' AND e.entry_date <= $3), 0)::bigint \
             AS invested, \
             coalesce(sum(e.amount_cents) FILTER (WHERE e.entry_group = 'redemption' \
             AND c.risk = 'low' AND e.status = 'settled' AND e.entry_date <= $3), 0)::bigint \
             AS redeemed, \
             coalesce(sum(e.amount_cents) FILTER (WHERE e.entry_group = 'expense' \
             AND e.status <> 'cancelled' AND e.entry_date BETWEEN $4 AND $5), 0)::bigint \
             AS expenses_in_window, \
             min(e.entry_date) FILTER (WHERE e.entry_group = 'expense' \
             AND e.status <> 'cancelled') AS first_expense \
             FROM finance.entries e \
             JOIN finance.categories c \
             ON c.workspace_id = e.workspace_id AND c.book_id = e.book_id AND c.id = e.category_id \
             WHERE e.workspace_id = $1 AND e.book_id = $2 AND e.deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(window.today)
        .bind(window.first_day())
        .bind(window.last_day())
        .fetch_one(&self.pool)
        .await?;
        Ok(ReserveMovements {
            invested: row.invested,
            redeemed: row.redeemed,
            expenses_in_window: row.expenses_in_window,
            first_expense: row.first_expense,
        })
    }

    async fn create_goal(
        &self,
        goal: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(goal).await?;
        let created = sqlx::query(
            "INSERT INTO finance.reserve_goals (id, workspace_id, book_id, months, version) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (book_id) DO NOTHING",
        )
        .bind(goal.id())
        .bind(goal.workspace_id())
        .bind(goal.book_id())
        .bind(goal.data().months)
        .bind(goal.version())
        .execute(&mut *tx)
        .await?;
        finish(tx, created.rows_affected(), event).await
    }

    async fn update_goal(
        &self,
        before: &ReserveGoal,
        after: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.begin(before).await?;
        let updated = sqlx::query(
            "UPDATE finance.reserve_goals SET months = $5, version = $6, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.data().months)
        .bind(after.version())
        .execute(&mut *tx)
        .await?;
        finish(tx, updated.rows_affected(), event).await
    }
}

#[cfg(test)]
mod tests;
