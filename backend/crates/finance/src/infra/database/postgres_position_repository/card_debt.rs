use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::StoredPosition;
use crate::enterprise::entities::{CardDebt, CardDebtData};
use crate::enterprise::value_objects::{Amount, MonthlyRate};

#[derive(sqlx::FromRow)]
pub struct CardDebtRow {
    name: String,
    balance_cents: i64,
    monthly_rate: Decimal,
    monthly_payment_cents: i64,
    card_id: Option<Uuid>,
    external_reference: Option<String>,
}

impl TryFrom<CardDebtRow> for CardDebtData {
    type Error = UseCaseError;

    fn try_from(row: CardDebtRow) -> Result<Self, Self::Error> {
        Ok(Self {
            name: row.name,
            balance: Amount::new("balance", row.balance_cents)?,
            monthly_rate: MonthlyRate::new("monthly_rate", row.monthly_rate)?,
            monthly_payment: Amount::new("monthly_payment", row.monthly_payment_cents)?,
            card_id: row.card_id,
            external_reference: row.external_reference,
        })
    }
}

#[async_trait]
impl StoredPosition for CardDebtData {
    const TABLE: &'static str = "card_debts";
    const COLUMNS: &'static str =
        "name, balance_cents, monthly_rate, monthly_payment_cents, card_id, external_reference";
    type Row = CardDebtRow;

    async fn insert(conn: &mut PgConnection, record: &CardDebt) -> Result<(), sqlx::Error> {
        let data = record.data();
        sqlx::query(
            "INSERT INTO finance.card_debts (workspace_id, book_id, id, version, name, \
             balance_cents, monthly_rate, monthly_payment_cents, card_id, external_reference) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&data.name)
        .bind(data.balance.cents())
        .bind(data.monthly_rate.percentage())
        .bind(data.monthly_payment.cents())
        .bind(data.card_id)
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(
        conn: &mut PgConnection,
        before: &CardDebt,
        after: &CardDebt,
    ) -> Result<u64, sqlx::Error> {
        let data = after.data();
        sqlx::query(
            "UPDATE finance.card_debts SET version = $5, name = $6, balance_cents = $7, \
             monthly_rate = $8, monthly_payment_cents = $9, card_id = $10, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.version())
        .bind(&data.name)
        .bind(data.balance.cents())
        .bind(data.monthly_rate.percentage())
        .bind(data.monthly_payment.cents())
        .bind(data.card_id)
        .execute(conn)
        .await
        .map(|result| result.rows_affected())
    }
}
