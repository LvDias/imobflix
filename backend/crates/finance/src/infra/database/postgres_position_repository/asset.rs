use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;

use super::StoredPosition;
use crate::enterprise::entities::{Asset, AssetData};
use crate::enterprise::value_objects::{Amount, AssetKind};

#[derive(sqlx::FromRow)]
pub struct AssetRow {
    name: String,
    kind: String,
    value_cents: i64,
    valued_on: Date,
    note: Option<String>,
    external_reference: Option<String>,
}

impl TryFrom<AssetRow> for AssetData {
    type Error = UseCaseError;

    fn try_from(row: AssetRow) -> Result<Self, Self::Error> {
        Ok(Self {
            name: row.name,
            kind: AssetKind::parse(&row.kind)?,
            value: Amount::new("value", row.value_cents)?,
            valued_on: row.valued_on,
            note: row.note,
            external_reference: row.external_reference,
        })
    }
}

#[async_trait]
impl StoredPosition for AssetData {
    const TABLE: &'static str = "assets";
    const COLUMNS: &'static str = "name, kind, value_cents, valued_on, note, external_reference";
    type Row = AssetRow;

    async fn insert(conn: &mut PgConnection, record: &Asset) -> Result<(), sqlx::Error> {
        let data = record.data();
        sqlx::query(
            "INSERT INTO finance.assets (workspace_id, book_id, id, version, name, kind, \
             value_cents, valued_on, note, external_reference) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&data.name)
        .bind(data.kind.as_str())
        .bind(data.value.cents())
        .bind(data.valued_on)
        .bind(&data.note)
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(
        conn: &mut PgConnection,
        before: &Asset,
        after: &Asset,
    ) -> Result<u64, sqlx::Error> {
        let data = after.data();
        sqlx::query(
            "UPDATE finance.assets SET version = $5, name = $6, kind = $7, value_cents = $8, \
             valued_on = $9, note = $10, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.book_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.version())
        .bind(&data.name)
        .bind(data.kind.as_str())
        .bind(data.value.cents())
        .bind(data.valued_on)
        .bind(&data.note)
        .execute(conn)
        .await
        .map(|result| result.rows_affected())
    }
}
