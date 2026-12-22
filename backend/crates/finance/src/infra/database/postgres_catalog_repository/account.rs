use async_trait::async_trait;
use sqlx::PgConnection;

use super::StoredRecord;
use crate::enterprise::entities::{Account, AccountData};
use crate::enterprise::value_objects::LastDigits;

#[async_trait]
impl StoredRecord for AccountData {
    const TABLE: &'static str = "accounts";
    const REPEATED_NAME: &'static str = "Já existe uma conta bancária com este nome.";

    async fn insert(conn: &mut PgConnection, record: &Account) -> Result<(), sqlx::Error> {
        let data = record.data();
        sqlx::query(
            "INSERT INTO finance.accounts \
             (workspace_id, book_id, id, version, name, bank, last_digits) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&data.name)
        .bind(&data.bank)
        .bind(data.last_digits.as_ref().map(LastDigits::as_str))
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(conn: &mut PgConnection, after: &Account) -> Result<(), sqlx::Error> {
        let data = after.data();
        sqlx::query(
            "UPDATE finance.accounts SET version = $4, name = $5, bank = $6, last_digits = $7, \
             updated_at = now() WHERE workspace_id = $1 AND book_id = $2 AND id = $3",
        )
        .bind(after.workspace_id())
        .bind(after.book_id())
        .bind(after.id())
        .bind(after.version())
        .bind(&data.name)
        .bind(&data.bank)
        .bind(data.last_digits.as_ref().map(LastDigits::as_str))
        .execute(conn)
        .await
        .map(|_| ())
    }
}
