use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, outbox};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use crate::application::repositories::traits::{
    RentalFeeChange, RentalFeeRepository, RentalFeeSource,
};
use crate::enterprise::entities::{Entry, RentalFee, RentalFeeRecord};
use crate::enterprise::value_objects::{Amount, RentalFeeStatus};

macro_rules! select_fees {
    ($rest:literal) => {
        concat!(
            "SELECT id, workspace_id, record_id, rental_id, status, book_id, amount_cents, \
             reviewed_at, version FROM finance.rental_fees f WHERE workspace_id = $1 AND ",
            $rest
        )
    };
}

pub struct PostgresRentalFeeRepository {
    pool: PgPool,
}

impl PostgresRentalFeeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct FeeRow {
    id: Uuid,
    workspace_id: Uuid,
    record_id: Uuid,
    rental_id: Uuid,
    status: String,
    book_id: Option<Uuid>,
    amount_cents: Option<i64>,
    reviewed_at: Option<OffsetDateTime>,
    version: i32,
}

impl TryFrom<FeeRow> for RentalFee {
    type Error = UseCaseError;

    fn try_from(row: FeeRow) -> Result<Self, Self::Error> {
        Ok(Self::restore(RentalFeeRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            record_id: row.record_id,
            rental_id: row.rental_id,
            status: RentalFeeStatus::parse(&row.status)?,
            book_id: row.book_id,
            amount_cents: row.amount_cents,
            reviewed_at: row.reviewed_at,
            version: row.version,
        }))
    }
}

fn read(rows: Vec<FeeRow>) -> Result<Vec<RentalFee>, UseCaseError> {
    rows.into_iter().map(TryInto::try_into).collect()
}

#[async_trait]
impl RentalFeeRepository for PostgresRentalFeeRepository {
    async fn create(&self, source: &RentalFeeSource) -> Result<(), UseCaseError> {
        sqlx::query(
            "INSERT INTO finance.rental_fees \
             (id, workspace_id, record_id, rental_id, property_id, status, version) \
             VALUES ($1, $2, $3, $4, $5, $6, 1) \
             ON CONFLICT ON CONSTRAINT rental_fees_record_key DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(source.workspace_id)
        .bind(source.record_id)
        .bind(source.rental_id)
        .bind(source.property_id)
        .bind(RentalFeeStatus::Cancelled.as_str())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<RentalFee>, UseCaseError> {
        sqlx::query_as::<_, FeeRow>(select_fees!("id = $2"))
            .bind(workspace_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn find_by_record(
        &self,
        workspace_id: Uuid,
        record_id: Uuid,
    ) -> Result<Option<RentalFee>, UseCaseError> {
        sqlx::query_as::<_, FeeRow>(select_fees!("record_id = $2"))
            .bind(workspace_id)
            .bind(record_id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn confirmed_of_rental(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Vec<RentalFee>, UseCaseError> {
        let rows = sqlx::query_as::<_, FeeRow>(select_fees!(
            "rental_id = $2 AND status IN ('confirmed', 'issue') \
             AND NOT EXISTS (SELECT 1 FROM finance.books b WHERE b.workspace_id = f.workspace_id \
             AND b.id = f.book_id AND b.deleted_at IS NOT NULL)"
        ))
        .bind(workspace_id)
        .bind(rental_id)
        .fetch_all(&self.pool)
        .await?;
        read(rows)
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        status: RentalFeeStatus,
        page: PageRequest,
    ) -> Result<Vec<RentalFee>, UseCaseError> {
        let rows = sqlx::query_as::<_, FeeRow>(select_fees!(
            "(book_id IS NULL OR book_id = ANY ($2)) AND status = $3 \
             ORDER BY coalesce(reviewed_at, created_at) DESC, id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(workspace_id)
        .bind(book_ids)
        .bind(status.as_str())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        read(rows)
    }

    async fn counts(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<(RentalFeeStatus, u64)>, UseCaseError> {
        sqlx::query_as::<_, (String, i64)>(
            "SELECT status, count(*) FROM finance.rental_fees WHERE workspace_id = $1 \
             AND (book_id IS NULL OR book_id = ANY ($2)) GROUP BY status",
        )
        .bind(workspace_id)
        .bind(book_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(status, count)| Ok((RentalFeeStatus::parse(&status)?, count.unsigned_abs())))
        .collect()
    }

    async fn entry_dates(
        &self,
        workspace_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, Date)>, UseCaseError> {
        Ok(sqlx::query_as(
            "SELECT origin_id, entry_date FROM finance.entries WHERE workspace_id = $1 \
             AND origin = 'rental_fee' AND origin_id = ANY ($2) AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn live_entries(
        &self,
        workspace_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND origin = 'rental_fee' \
             AND origin_id = ANY ($2) AND status <> 'cancelled' AND deleted_at IS NULL ORDER BY id"
        ))
        .bind(workspace_id)
        .bind(ids)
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
        rental_id: Uuid,
        amount: Amount,
        (first_day, last_day): (Date, Date),
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
             AND entry_date BETWEEN $3 AND $4 AND amount_cents = $5 \
             AND entry_group = 'income' AND status <> 'cancelled' \
             AND (origin <> 'rental_fee' OR origin_id IN (SELECT id FROM finance.rental_fees \
             WHERE workspace_id = $1 AND rental_id = $6 AND amount_cents = 0)) \
             AND transfer_id IS NULL AND deleted_at IS NULL ORDER BY id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(first_day)
        .bind(last_day)
        .bind(amount.cents())
        .bind(rental_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn save(&self, change: &RentalFeeChange<'_>) -> Result<(), UseCaseError> {
        let (before, after) = (change.before.record(), change.after.record());
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE finance.rental_fees SET status = $4, book_id = $5, amount_cents = $6, \
             reviewed_at = $7, version = $8, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND version = $3",
        )
        .bind(before.workspace_id)
        .bind(before.id)
        .bind(before.version)
        .bind(after.status.as_str())
        .bind(after.book_id)
        .bind(after.amount_cents)
        .bind(after.reviewed_at)
        .bind(after.version)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(UseCaseError::Conflict("rental fee".into()));
        }
        // The version already lets only one through. The action may be of a confirmation that went back to the review.
        if let Some(action) = change.action {
            claim_action(&mut tx, action, &change.batch.created_ids()).await?;
        }
        write_entries(&mut tx, change.batch).await?;
        if let Some(event) = change.event {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
