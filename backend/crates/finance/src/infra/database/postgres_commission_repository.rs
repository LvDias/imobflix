use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{PageRequest, UseCaseError, outbox};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use crate::application::repositories::traits::{
    CommissionChange, CommissionRepository, DealReopening,
};
use crate::enterprise::entities::{ClosedDeal, Commission, CommissionRecord, Entry, Partner};
use crate::enterprise::value_objects::{Amount, CommissionIssue, CommissionStatus};

macro_rules! select_commissions {
    ($rest:literal) => {
        concat!(
            "SELECT id, workspace_id, deal_id, closing_id, closed_on, sale_value_cents, \
             fee_cents, fee_percentage, status, book_id, amount_cents, partner_name, \
             partner_creci, partner_creci_state, partner_percentage, partner_share_cents, partner_planned_on, issue_reason, \
             reviewed_at, reopened_at, resolved_at, version FROM finance.commissions \
             WHERE workspace_id = $1 AND closed_on IS NOT NULL AND ",
            $rest
        )
    };
}

pub struct PostgresCommissionRepository {
    pool: PgPool,
}

impl PostgresCommissionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct CommissionRow {
    id: Uuid,
    workspace_id: Uuid,
    deal_id: Uuid,
    closing_id: Uuid,
    closed_on: Date,
    sale_value_cents: i64,
    fee_cents: i64,
    fee_percentage: Decimal,
    status: String,
    book_id: Option<Uuid>,
    amount_cents: Option<i64>,
    partner_name: Option<String>,
    partner_creci: Option<String>,
    partner_creci_state: Option<String>,
    partner_percentage: Option<Decimal>,
    partner_share_cents: Option<i64>,
    partner_planned_on: Option<Date>,
    issue_reason: Option<String>,
    reviewed_at: Option<OffsetDateTime>,
    reopened_at: Option<OffsetDateTime>,
    resolved_at: Option<OffsetDateTime>,
    version: i32,
}

impl TryFrom<CommissionRow> for Commission {
    type Error = UseCaseError;

    fn try_from(row: CommissionRow) -> Result<Self, Self::Error> {
        let partner = match (
            row.partner_name,
            row.partner_creci,
            row.partner_creci_state,
            row.partner_share_cents,
        ) {
            (Some(name), Some(creci), Some(creci_state), Some(cents)) => Some(Partner {
                name,
                creci,
                creci_state,
                percentage: row.partner_percentage,
                share: Amount::new("amount", cents)?,
                planned_on: row.partner_planned_on,
            }),
            _ => None,
        };
        Ok(Self::restore(CommissionRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            deal: ClosedDeal {
                deal_id: row.deal_id,
                closing_id: row.closing_id,
                closed_on: row.closed_on,
                sale_value: row.sale_value_cents,
                fee: row.fee_cents,
                fee_percentage: row.fee_percentage,
            },
            status: CommissionStatus::parse(&row.status)?,
            book_id: row.book_id,
            amount: row
                .amount_cents
                .map(|cents| Amount::new("amount", cents))
                .transpose()?,
            partner,
            issue: row
                .issue_reason
                .as_deref()
                .map(CommissionIssue::parse)
                .transpose()?,
            reviewed_at: row.reviewed_at,
            reopened_at: row.reopened_at,
            resolved_at: row.resolved_at,
            version: row.version,
        }))
    }
}

#[async_trait]
impl CommissionRepository for PostgresCommissionRepository {
    async fn create(&self, commission: &Commission) -> Result<(), UseCaseError> {
        let record = commission.record();
        sqlx::query(
            "INSERT INTO finance.commissions (id, workspace_id, deal_id, closing_id, closed_on, \
             sale_value_cents, fee_cents, fee_percentage, status, version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
             ON CONFLICT ON CONSTRAINT commissions_closing_key DO NOTHING",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.deal.deal_id)
        .bind(record.deal.closing_id)
        .bind(record.deal.closed_on)
        .bind(record.deal.sale_value)
        .bind(record.deal.fee)
        .bind(record.deal.fee_percentage)
        .bind(record.status.as_str())
        .bind(record.version)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn keep_early_reopening(&self, reopening: &DealReopening) -> Result<bool, UseCaseError> {
        let kept = sqlx::query(
            "INSERT INTO finance.commissions \
             (id, workspace_id, deal_id, closing_id, status, reopened_at, version) \
             VALUES ($1, $2, $3, $4, $5, $6, 1) \
             ON CONFLICT ON CONSTRAINT commissions_closing_key DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(reopening.workspace_id)
        .bind(reopening.deal_id)
        .bind(reopening.closing_id)
        .bind(CommissionStatus::Reopened.as_str())
        .bind(reopening.reopened_at)
        .execute(&self.pool)
        .await?;
        Ok(kept.rows_affected() == 1)
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Commission>, UseCaseError> {
        sqlx::query_as::<_, CommissionRow>(select_commissions!("id = $2"))
            .bind(workspace_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn find_by_closing(
        &self,
        workspace_id: Uuid,
        closing_id: Uuid,
    ) -> Result<Option<Commission>, UseCaseError> {
        sqlx::query_as::<_, CommissionRow>(select_commissions!("closing_id = $2"))
            .bind(workspace_id)
            .bind(closing_id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        statuses: &[CommissionStatus],
        page: PageRequest,
    ) -> Result<Vec<Commission>, UseCaseError> {
        let statuses: Vec<&str> = statuses.iter().map(|status| status.as_str()).collect();
        sqlx::query_as::<_, CommissionRow>(select_commissions!(
            "(book_id IS NULL OR book_id = ANY ($2)) AND status = ANY ($3) \
             ORDER BY coalesce(reviewed_at, created_at) DESC, id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(workspace_id)
        .bind(book_ids)
        .bind(statuses)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn counts(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<(CommissionStatus, u64)>, UseCaseError> {
        sqlx::query_as::<_, (String, i64)>(
            "SELECT status, count(*) FROM finance.commissions \
             WHERE workspace_id = $1 AND closed_on IS NOT NULL \
             AND (book_id IS NULL OR book_id = ANY ($2)) GROUP BY status",
        )
        .bind(workspace_id)
        .bind(book_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(status, count)| Ok((CommissionStatus::parse(&status)?, count.unsigned_abs())))
        .collect()
    }

    async fn deals_with_issue(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        deal_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT c.deal_id FROM finance.commissions c WHERE c.workspace_id = $1 \
             AND c.book_id = ANY ($2) AND c.deal_id = ANY ($3) AND c.status IN ('issue', 'resolved') \
             AND (c.status = 'issue' OR EXISTS (SELECT 1 FROM finance.entries e \
             WHERE e.workspace_id = c.workspace_id AND e.origin_id = c.id \
             AND e.origin IN ('commission', 'commission_share') AND e.status = 'settled' AND e.deleted_at IS NULL))",
        )
        .bind(workspace_id)
        .bind(book_ids)
        .bind(deal_ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn entries_of(
        &self,
        workspace_id: Uuid,
        commission_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 \
             AND origin IN ('commission', 'commission_share') AND origin_id = ANY ($2) \
             AND deleted_at IS NULL ORDER BY entry_date, id"
        ))
        .bind(workspace_id)
        .bind(commission_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn income_like(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        cents: &[i64],
        (first_day, last_day): (Date, Date),
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
             AND entry_date BETWEEN $3 AND $4 AND amount_cents = ANY ($5) \
             AND entry_group = 'income' AND status <> 'cancelled' AND origin <> 'commission' \
             AND transfer_id IS NULL AND deleted_at IS NULL ORDER BY id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(first_day)
        .bind(last_day)
        .bind(cents)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn save(&self, change: &CommissionChange<'_>) -> Result<(), UseCaseError> {
        let (before, after) = (change.before.record(), change.after.record());
        let partner = after.partner.as_ref();
        let mut tx = self.pool.begin().await?;
        if let Some(action) = change.action {
            let ids = change.batch.created_ids();
            if claim_action(&mut tx, action, &ids).await?.is_some() {
                return Ok(());
            }
        }
        let updated = sqlx::query(
            "UPDATE finance.commissions SET status = $4, book_id = $5, amount_cents = $6, \
             issue_reason = $7, reviewed_at = $8, reopened_at = $9, resolved_at = $10, \
             version = $11, partner_name = $12, partner_creci = $13, partner_creci_state = $14, \
             partner_percentage = $15, partner_share_cents = $16, \
             partner_planned_on = $17, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND version = $3",
        )
        .bind(before.workspace_id)
        .bind(before.id)
        .bind(before.version)
        .bind(after.status.as_str())
        .bind(after.book_id)
        .bind(after.amount.map(Amount::cents))
        .bind(after.issue.map(CommissionIssue::as_str))
        .bind(after.reviewed_at)
        .bind(after.reopened_at)
        .bind(after.resolved_at)
        .bind(after.version)
        .bind(partner.map(|partner| partner.name.as_str()))
        .bind(partner.map(|partner| partner.creci.as_str()))
        .bind(partner.map(|partner| partner.creci_state.as_str()))
        .bind(partner.and_then(|partner| partner.percentage))
        .bind(partner.map(|partner| partner.share.cents()))
        .bind(partner.and_then(|partner| partner.planned_on))
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(UseCaseError::Conflict("commission".into()));
        }
        write_entries(&mut tx, change.batch).await?;
        if let Some(event) = change.event {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
