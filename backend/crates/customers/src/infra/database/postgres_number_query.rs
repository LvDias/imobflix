use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgPool, QueryBuilder};

use super::postgres_contact_repository::{FILTER_BINDS, filtered};
use super::postgres_deal_query::{IS_OPEN, push_matching};
use crate::application::queries::{
    DealFilter, Group, Measure, NumberQuery, Numbers, Period, Total,
};
use crate::application::scope::Scope;
use crate::enterprise::value_objects::FunnelKind;

/// A rent never enters the same sum as the price of a sale.
fn sales() -> DealFilter {
    DealFilter {
        funnel: Some(FunnelKind::Sale),
        ..DealFilter::default()
    }
}

pub struct PostgresNumberQuery {
    pool: PgPool,
}

impl PostgresNumberQuery {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn open_deals(&self, scope: Scope) -> Result<Vec<Row>, UseCaseError> {
        let mut query = QueryBuilder::new(
            "SELECT s.id::text AS key, s.name, count(seen.stage_id) AS count, \
             coalesce(sum(seen.value_cents), 0)::bigint AS value_cents, \
             count(seen.stage_id) - count(seen.value_cents) AS without_value \
             FROM customers.stages s LEFT JOIN (SELECT d.stage_id, d.value_cents",
        );
        push_matching(&mut query, scope, &sales());
        query
            .push(format!(
                " AND {IS_OPEN}) seen ON seen.stage_id = s.id \
                 WHERE s.deleted_at IS NULL AND s.funnel = 'sale' AND s.kind IN ('new', 'open', 'documentation') \
                 AND s.workspace_id = "
            ))
            .push_bind(scope.workspace_id())
            .push(" GROUP BY s.id ORDER BY s.position, s.id");
        Ok(query.build_query_as().fetch_all(&self.pool).await?)
    }

    /// `key` and `ended` are SQL of this file. A lost deal without its day comes with a null key.
    async fn ended_deals(
        &self,
        scope: Scope,
        key: &str,
        ended: &str,
        period: Option<(&str, Period)>,
    ) -> Result<Vec<Row>, UseCaseError> {
        let key = match period {
            Some((day, _)) => format!("CASE WHEN {day} IS NOT NULL THEN {key} END"),
            None => key.to_string(),
        };
        let mut query = QueryBuilder::new(format!(
            "SELECT {key} AS key, NULL::text AS name, count(*) AS count, \
             coalesce(sum(d.value_cents), 0)::bigint AS value_cents, \
             count(*) - count(d.value_cents) AS without_value"
        ));
        push_matching(&mut query, scope, &sales());
        query.push(format!(" AND {ended}"));
        if let Some((day, period)) = period {
            query
                .push(format!(" AND ({day} IS NULL OR {day} BETWEEN "))
                .push_bind(period.from())
                .push(" AND ")
                .push_bind(period.to())
                .push(")");
        }
        query.push(" GROUP BY 1 ORDER BY count(*) DESC, 1");
        Ok(query.build_query_as().fetch_all(&self.pool).await?)
    }

    async fn contacts(
        &self,
        scope: Scope,
        key: &str,
        period: Option<Period>,
    ) -> Result<Vec<Row>, UseCaseError> {
        let filtered = filtered();
        let (from, to) = (FILTER_BINDS + 1, FILTER_BINDS + 2);
        let sql = format!(
            "SELECT {key} AS key, NULL::text AS name, count(*) AS count, 0::bigint AS value_cents, \
             0::bigint AS without_value {filtered} \
             AND (${from}::date IS NULL OR c.first_contact_on BETWEEN ${from} AND ${to}::date) \
             GROUP BY 1 ORDER BY count(*) DESC, 1"
        );
        // The filter of the list, with nothing chosen in it.
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(scope.workspace_id())
            .bind(None::<&str>)
            .bind(None::<&str>)
            .bind(false)
            .bind(None::<&str>)
            .bind(None::<&str>)
            .bind(None::<&str>)
            .bind(None::<uuid::Uuid>)
            .bind(None::<&str>)
            .bind(scope.only_member())
            .bind(false)
            .bind(false)
            .bind(period.map(Period::from))
            .bind(period.map(Period::to))
            .fetch_all(&self.pool)
            .await?)
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    key: Option<String>,
    name: Option<String>,
    count: i64,
    value_cents: i64,
    without_value: i64,
}

#[async_trait]
impl NumberQuery for PostgresNumberQuery {
    async fn numbers(&self, scope: Scope, measure: Measure) -> Result<Numbers, UseCaseError> {
        const LOST: &str = "d.loss_reason IS NOT NULL";
        let rows = match measure {
            Measure::OpenDealsByStage => self.open_deals(scope).await?,
            // By month without the period: the same rows are read, and the first month of all is known.
            Measure::ClosedDealsByMonth(_) => {
                let key = "to_char(d.closed_on, 'YYYY-MM')";
                self.ended_deals(scope, key, "d.closed_on IS NOT NULL", None)
                    .await?
            }
            Measure::LostDealsByMonth(_) => {
                let key = "to_char(d.lost_on, 'YYYY-MM')";
                self.ended_deals(scope, key, LOST, None).await?
            }
            Measure::LostDealsByReason(period) => {
                let period = period.map(|period| ("d.lost_on", period));
                self.ended_deals(scope, "d.loss_reason", LOST, period)
                    .await?
            }
            Measure::ContactsBySource(period) => {
                self.contacts(scope, "coalesce(c.source, 'none')", period)
                    .await?
            }
            Measure::ContactsByMonth(_) => {
                self.contacts(scope, "to_char(c.first_contact_on, 'YYYY-MM')", None)
                    .await?
            }
        };
        let mut numbers = Numbers::default();
        for row in rows {
            let total = Total {
                count: row.count.unsigned_abs(),
                value_cents: row.value_cents,
                without_value: row.without_value.unsigned_abs(),
            };
            match row.key {
                Some(key) => numbers.groups.push(Group {
                    key,
                    name: row.name,
                    total,
                }),
                None => numbers.undated = total,
            }
        }
        Ok(numbers)
    }
}

#[cfg(test)]
mod tests;
