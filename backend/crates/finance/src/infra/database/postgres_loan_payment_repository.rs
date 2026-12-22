use async_trait::async_trait;
use shared_kernel::{UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::entry_store::write_entries;
use super::postgres_position_repository::{StoredPosition, ensure_written};
use super::references::{Reference, hold_references};
use crate::application::repositories::traits::{
    LoanChange, LoanPaymentChange, LoanPaymentRepository,
};
use crate::enterprise::entities::{Loan, LoanData, LoanPayment};
use crate::enterprise::value_objects::Amount;

pub struct PostgresLoanPaymentRepository {
    pool: PgPool,
}

impl PostgresLoanPaymentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    installment_number: i16,
    entry_id: Uuid,
    entry_date: Date,
    amount_cents: i64,
}

async fn write_payment(
    conn: &mut PgConnection,
    loan: &Loan,
    change: &LoanPaymentChange,
) -> Result<(), UseCaseError> {
    let written = match change {
        LoanPaymentChange::Recorded(payment) => {
            sqlx::query(
                "INSERT INTO finance.loan_payments \
                 (id, workspace_id, book_id, loan_id, installment_number, entry_id) \
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(payment.id)
            .bind(loan.workspace_id())
            .bind(loan.book_id())
            .bind(loan.id())
            .bind(payment.number.cast_signed())
            .bind(payment.entry_id)
            .execute(conn)
            .await?
        }
        LoanPaymentChange::Undone(payment) => {
            sqlx::query(
                "UPDATE finance.loan_payments SET deleted_at = now() WHERE workspace_id = $1 \
                 AND book_id = $2 AND loan_id = $3 AND id = $4 AND deleted_at IS NULL",
            )
            .bind(loan.workspace_id())
            .bind(loan.book_id())
            .bind(loan.id())
            .bind(payment.id)
            .execute(conn)
            .await?
        }
    };
    ensure_written::<LoanData>(written.rows_affected())
}

#[async_trait]
impl LoanPaymentRepository for PostgresLoanPaymentRepository {
    async fn last(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        loan_id: Uuid,
        limit: u32,
    ) -> Result<Vec<LoanPayment>, UseCaseError> {
        sqlx::query_as::<_, PaymentRow>(
            "SELECT p.id, p.installment_number, p.entry_id, e.entry_date, e.amount_cents \
             FROM finance.loan_payments p JOIN finance.entries e \
             ON e.workspace_id = p.workspace_id AND e.book_id = p.book_id AND e.id = p.entry_id \
             WHERE p.workspace_id = $1 AND p.book_id = $2 AND p.loan_id = $3 \
             AND p.deleted_at IS NULL ORDER BY p.installment_number DESC, p.id LIMIT $4",
        )
        .bind(workspace_id)
        .bind(book_id)
        .bind(loan_id)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(LoanPayment {
                id: row.id,
                number: row.installment_number.unsigned_abs(),
                entry_id: row.entry_id,
                date: row.entry_date,
                amount: Amount::new("amount", row.amount_cents)?,
            })
        })
        .collect()
    }

    async fn save(&self, change: &LoanChange) -> Result<(), UseCaseError> {
        let LoanChange { before, after, .. } = change;
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(before.book_id());
        hold_references(&mut tx, before.workspace_id(), [book]).await?;
        ensure_written::<LoanData>(LoanData::write(&mut tx, before, after).await?)?;
        write_entries(&mut tx, &change.batch).await?;
        write_payment(&mut tx, before, &change.payment).await?;
        outbox::publish(&mut tx, &change.event).await?;
        tx.commit().await?;
        Ok(())
    }
}
