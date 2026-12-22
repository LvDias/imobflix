use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use super::postgres_position_repository::read;
use crate::application::calculation::away_from_requests;
use crate::application::repositories::traits::NetWorthRepository;
use crate::enterprise::entities::{Loan, LoanData, NetWorth, RiskTotal};
use crate::enterprise::value_objects::Risk;

pub struct PostgresNetWorthRepository {
    pool: PgPool,
}

impl PostgresNetWorthRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl NetWorthRepository for PostgresNetWorthRepository {
    async fn net_worth(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        today: Date,
    ) -> Result<NetWorth, UseCaseError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?;
        let (assets, card_debts): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT coalesce(sum(value_cents), 0)::bigint FROM finance.assets \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL), \
             (SELECT coalesce(sum(balance_cents), 0)::bigint FROM finance.card_debts \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL)",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_one(&mut *tx)
        .await?;
        let risks = sqlx::query_as::<_, (String, i64, i64)>(
            "SELECT c.risk, \
             coalesce(sum(e.amount_cents) FILTER (WHERE e.entry_group = 'investment'), 0)::bigint, \
             coalesce(sum(e.amount_cents) FILTER (WHERE e.entry_group = 'redemption'), 0)::bigint \
             FROM finance.entries e JOIN finance.categories c \
             ON c.workspace_id = e.workspace_id AND c.book_id = e.book_id AND c.id = e.category_id \
             WHERE e.workspace_id = $1 AND e.book_id = $2 AND e.deleted_at IS NULL \
             AND e.entry_group IN ('investment', 'redemption') AND e.status = 'settled' \
             AND e.entry_date <= $3 GROUP BY c.risk",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(today)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|(risk, invested, redeemed)| {
            Ok(RiskTotal {
                risk: Risk::parse(&risk)?,
                invested,
                redeemed,
            })
        })
        .collect::<Result<Vec<_>, UseCaseError>>()?;
        let loans = read::<LoanData>(&mut tx, workspace_id, book_id, None).await?;
        tx.commit().await?;
        let outstanding =
            away_from_requests(move || loans.iter().map(Loan::outstanding).sum()).await?;
        Ok(NetWorth::new(assets, &risks, outstanding, card_debts))
    }
}

#[cfg(test)]
mod tests;
