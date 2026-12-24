use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;

use super::StoredPosition;
use crate::enterprise::entities::{Loan, LoanData};
use crate::enterprise::value_objects::{Amount, BillingDay, MonthlyRate};

#[derive(sqlx::FromRow)]
pub struct LoanRow {
    name: String,
    installment_cents: i64,
    total_installments: i16,
    paid_installments: i16,
    next_due_on: Date,
    due_day: i16,
    monthly_rate: Option<Decimal>,
    external_reference: Option<String>,
}

impl TryFrom<LoanRow> for LoanData {
    type Error = UseCaseError;

    fn try_from(row: LoanRow) -> Result<Self, Self::Error> {
        Ok(Self {
            name: row.name,
            installment: Amount::new("installment", row.installment_cents)?,
            total_installments: row.total_installments.unsigned_abs(),
            paid_installments: row.paid_installments.unsigned_abs(),
            next_due_on: row.next_due_on,
            due_day: Some(BillingDay::new("due_day", row.due_day.into())?),
            monthly_rate: row
                .monthly_rate
                .map(|rate| MonthlyRate::new("monthly_rate", rate))
                .transpose()?,
            external_reference: row.external_reference,
        })
    }
}

async fn last_recorded(conn: &mut PgConnection, loan: &Loan) -> Result<Option<u16>, UseCaseError> {
    let number: Option<i16> = sqlx::query_scalar(
        "SELECT max(installment_number) FROM finance.loan_payments \
         WHERE workspace_id = $1 AND book_id = $2 AND loan_id = $3 AND deleted_at IS NULL",
    )
    .bind(loan.workspace_id())
    .bind(loan.book_id())
    .bind(loan.id())
    .fetch_one(conn)
    .await?;
    Ok(number.map(i16::unsigned_abs))
}

#[async_trait]
impl StoredPosition for LoanData {
    const TABLE: &'static str = "loans";
    const COLUMNS: &'static str = "name, installment_cents, total_installments, \
         paid_installments, next_due_on, due_day, monthly_rate, external_reference";
    type Row = LoanRow;

    async fn insert(conn: &mut PgConnection, record: &Loan) -> Result<(), sqlx::Error> {
        let data = record.data();
        sqlx::query(
            "INSERT INTO finance.loans (workspace_id, book_id, id, version, name, \
             installment_cents, total_installments, paid_installments, next_due_on, due_day, \
             monthly_rate, external_reference) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&data.name)
        .bind(data.installment.cents())
        .bind(data.total_installments.cast_signed())
        .bind(data.paid_installments.cast_signed())
        .bind(data.next_due_on)
        .bind(i16::from(data.due_day().get()))
        .bind(data.monthly_rate.map(MonthlyRate::percentage))
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(
        conn: &mut PgConnection,
        before: &Loan,
        after: &Loan,
    ) -> Result<u64, sqlx::Error> {
        let data = after.data();
        sqlx::query(
            "UPDATE finance.loans SET version = $5, name = $6, installment_cents = $7, \
             total_installments = $8, paid_installments = $9, next_due_on = $10, due_day = $11, \
             monthly_rate = $12, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.version())
        .bind(&data.name)
        .bind(data.installment.cents())
        .bind(data.total_installments.cast_signed())
        .bind(data.paid_installments.cast_signed())
        .bind(data.next_due_on)
        .bind(i16::from(data.due_day().get()))
        .bind(data.monthly_rate.map(MonthlyRate::percentage))
        .execute(conn)
        .await
        .map(|result| result.rows_affected())
    }

    async fn check_written(conn: &mut PgConnection, after: &Loan) -> Result<(), UseCaseError> {
        match last_recorded(conn, after).await? {
            Some(last) if after.data().paid_installments < last => {
                Err(UseCaseError::Refused(format!(
                    "A parcela {last} já foi registrada. Desfaça o registro antes de diminuir as \
                     parcelas pagas."
                )))
            }
            _ => Ok(()),
        }
    }

    async fn check_removed(conn: &mut PgConnection, record: &Loan) -> Result<(), UseCaseError> {
        if last_recorded(conn, record).await?.is_some() {
            return Err(UseCaseError::Refused(
                "Este empréstimo tem parcelas registradas. Desfaça os registros antes de excluir."
                    .into(),
            ));
        }
        Ok(())
    }
}
