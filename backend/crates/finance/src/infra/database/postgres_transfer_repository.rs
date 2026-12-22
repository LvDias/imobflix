use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use crate::application::action::Action;
use crate::application::repositories::traits::{
    ReconciliationFilter, ReconciliationPage, ReconciliationTotal, SUGGESTION_DAYS,
    SUGGESTIONS_MAX, TransferRepository, TransferWrite,
};
use crate::enterprise::entities::{Entry, Transfer};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus};

pub struct PostgresTransferRepository {
    pool: PgPool,
}

impl PostgresTransferRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

macro_rules! reconciled_entries {
    () => {
        " FROM (SELECT entry.*, EXISTS (SELECT 1 FROM finance.entries AS side \
              WHERE side.workspace_id = $1 AND side.transfer_id = entry.transfer_id \
              AND side.book_id <> $2 AND side.deleted_at IS NULL) AS is_paired \
              FROM finance.entries AS entry \
              WHERE entry.workspace_id = $1 AND entry.book_id = $2 \
              AND entry.entry_date BETWEEN $3 AND $4 AND entry.entry_group = ANY ($5) \
              AND entry.status <> $6 AND entry.deleted_at IS NULL) AS reconciled "
    };
}

#[derive(sqlx::FromRow)]
struct SuggestionRow {
    suggested_for: Uuid,
    #[sqlx(flatten)]
    entry: EntryRow,
}

fn entries(rows: Vec<EntryRow>) -> Result<Vec<Entry>, UseCaseError> {
    rows.into_iter().map(TryInto::try_into).collect()
}

#[async_trait]
impl TransferRepository for PostgresTransferRepository {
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

    async fn entries_of(
        &self,
        workspace_id: Uuid,
        transfer_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        entries(
            sqlx::query_as(concat!(
                "SELECT ",
                entry_columns!(),
                " FROM finance.entries WHERE workspace_id = $1 AND transfer_id = ANY ($2) \
                 AND deleted_at IS NULL ORDER BY entry_date, id"
            ))
            .bind(workspace_id)
            .bind(transfer_ids)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn write(&self, write: &TransferWrite<'_>) -> Result<Uuid, UseCaseError> {
        let workspace_id = write.batch.workspace_id();
        let mut tx = self.pool.begin().await?;
        if let Some(action) = write.action {
            let previous = claim_action(&mut tx, action, &[write.id]).await?;
            if let Some(id) = previous.and_then(|ids| ids.first().copied()) {
                return Ok(id);
            }
        }
        if write.known_entries.is_empty() {
            sqlx::query("INSERT INTO finance.transfers (id, workspace_id) VALUES ($1, $2)")
                .bind(write.id)
                .bind(workspace_id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "SELECT 1 FROM finance.transfers WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(workspace_id)
            .bind(write.id)
            .execute(&mut *tx)
            .await?;
            let current: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM finance.entries \
                 WHERE workspace_id = $1 AND transfer_id = $2 AND deleted_at IS NULL",
            )
            .bind(workspace_id)
            .bind(write.id)
            .fetch_all(&mut *tx)
            .await?;
            let is_same = current.len() == write.known_entries.len()
                && current.iter().all(|id| write.known_entries.contains(id));
            if !is_same {
                return Err(UseCaseError::Conflict("transfer".into()));
            }
        }
        write_entries(&mut tx, write.batch).await?;
        tx.commit().await?;
        Ok(write.id)
    }

    async fn reconciliation(
        &self,
        workspace_id: Uuid,
        filter: &ReconciliationFilter,
        page: PageRequest,
    ) -> Result<ReconciliationPage, UseCaseError> {
        let groups = [EntryGroup::Withdrawal, EntryGroup::Contribution].map(EntryGroup::as_str);
        let totals: Vec<(String, bool, i64, i64)> = sqlx::query_as(concat!(
            "SELECT entry_group, is_paired, count(*), sum(amount_cents)::bigint",
            reconciled_entries!(),
            "GROUP BY entry_group, is_paired"
        ))
        .bind(workspace_id)
        .bind(filter.book_id)
        .bind(filter.first_day)
        .bind(filter.last_day)
        .bind(groups)
        .bind(EntryStatus::Cancelled.as_str())
        .fetch_all(&self.pool)
        .await?;
        let rows = sqlx::query_as(concat!(
            "SELECT ",
            entry_columns!(),
            reconciled_entries!(),
            "WHERE is_paired = $7 ORDER BY entry_date, id LIMIT $8 OFFSET $9"
        ))
        .bind(workspace_id)
        .bind(filter.book_id)
        .bind(filter.first_day)
        .bind(filter.last_day)
        .bind(groups)
        .bind(EntryStatus::Cancelled.as_str())
        .bind(filter.is_paired)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(ReconciliationPage {
            entries: entries(rows)?,
            totals: totals
                .into_iter()
                .map(|(group, is_paired, count, cents)| {
                    Ok(ReconciliationTotal {
                        group: EntryGroup::parse(&group)?,
                        is_paired,
                        count: count.unsigned_abs(),
                        cents,
                    })
                })
                .collect::<Result<_, UseCaseError>>()?,
        })
    }

    async fn suggestions(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        entry_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, Entry)>, UseCaseError> {
        sqlx::query_as::<_, SuggestionRow>(concat!(
            "SELECT entry.id AS suggested_for, suggestion.* FROM finance.entries AS entry \
             CROSS JOIN LATERAL (SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
             AND entry_date BETWEEN entry.entry_date - $6 AND entry.entry_date + $6 \
             AND amount_cents = entry.amount_cents AND transfer_id IS NULL \
             AND entry_group = ANY (CASE WHEN entry.entry_group = ANY ($4) THEN $5 ELSE $4 END) \
             AND status <> $7 AND deleted_at IS NULL \
             ORDER BY abs(entry_date - entry.entry_date), entry_date, id LIMIT $8) AS suggestion \
             WHERE entry.workspace_id = $1 AND entry.id = ANY ($3) AND entry.deleted_at IS NULL \
             ORDER BY entry.id, abs(suggestion.entry_date - entry.entry_date), \
             suggestion.entry_date, suggestion.id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(entry_ids)
        .bind(Transfer::SENDER_GROUPS.map(EntryGroup::as_str))
        .bind(Transfer::RECEIVER_GROUPS.map(EntryGroup::as_str))
        .bind(i32::from(SUGGESTION_DAYS))
        .bind(EntryStatus::Cancelled.as_str())
        .bind(i64::from(SUGGESTIONS_MAX))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| Ok((row.suggested_for, row.entry.try_into()?)))
        .collect()
    }
}

#[cfg(test)]
mod tests;
