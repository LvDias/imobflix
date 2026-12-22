use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;

use super::StoredRecord;
use crate::enterprise::entities::{Card, CardData};
use crate::enterprise::value_objects::LastDigits;

#[async_trait]
impl StoredRecord for CardData {
    const TABLE: &'static str = "cards";
    const REPEATED_NAME: &'static str = "Já existe um cartão com este nome.";

    async fn insert(conn: &mut PgConnection, record: &Card) -> Result<(), sqlx::Error> {
        let data = record.data();
        sqlx::query(
            "INSERT INTO finance.cards \
             (workspace_id, book_id, id, version, name, limit_cents, closing_day, due_day, \
             last_digits, external_reference) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&data.name)
        .bind(data.limit.cents())
        .bind(i16::from(data.closing_day.get()))
        .bind(i16::from(data.due_day.get()))
        .bind(data.last_digits.as_ref().map(LastDigits::as_str))
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(conn: &mut PgConnection, after: &Card) -> Result<(), sqlx::Error> {
        let data = after.data();
        sqlx::query(
            "UPDATE finance.cards SET version = $4, name = $5, limit_cents = $6, \
             closing_day = $7, due_day = $8, last_digits = $9, external_reference = $10, \
             updated_at = now() WHERE workspace_id = $1 AND book_id = $2 AND id = $3",
        )
        .bind(after.workspace_id())
        .bind(after.book_id())
        .bind(after.id())
        .bind(after.version())
        .bind(&data.name)
        .bind(data.limit.cents())
        .bind(i16::from(data.closing_day.get()))
        .bind(i16::from(data.due_day.get()))
        .bind(data.last_digits.as_ref().map(LastDigits::as_str))
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn before_update(
        conn: &mut PgConnection,
        before: &Card,
        after: &Card,
        today: Date,
    ) -> Result<(), UseCaseError> {
        let days = |card: &Card| (card.data().closing_day, card.data().due_day);
        let Some(yesterday) = today.previous_day().filter(|_| days(before) != days(after)) else {
            return Ok(());
        };
        let (closing_day, due_day) = days(before);
        sqlx::query(
            "INSERT INTO finance.card_previous_days \
             (workspace_id, book_id, card_id, valid_until, closing_day, due_day) \
             SELECT $1, $2, $3, $4, $5, $6 WHERE EXISTS (SELECT 1 FROM finance.entries \
             WHERE workspace_id = $1 AND book_id = $2 AND card_id = $3 AND deleted_at IS NULL) \
             ON CONFLICT DO NOTHING",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(yesterday)
        .bind(i16::from(closing_day.get()))
        .bind(i16::from(due_day.get()))
        .execute(conn)
        .await?;
        Ok(())
    }

    async fn before_removal(conn: &mut PgConnection, record: &Card) -> Result<(), UseCaseError> {
        let has_pending: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.entries WHERE workspace_id = $1 \
             AND book_id = $2 AND card_id = $3 AND status = 'pending' AND deleted_at IS NULL)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .fetch_one(conn)
        .await?;
        if has_pending {
            return Err(UseCaseError::Refused(
                "Este cartão tem lançamentos aguardando. Registre o pagamento das faturas antes \
                 de excluir."
                    .into(),
            ));
        }
        Ok(())
    }
}
