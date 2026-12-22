use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;

use super::StoredRecord;
use crate::enterprise::entities::{Category, CategoryData};
use crate::enterprise::value_objects::Risk;
use crate::infra::database::uses::{CATEGORY_USES, is_used};

#[async_trait]
impl StoredRecord for CategoryData {
    const TABLE: &'static str = "categories";
    const REPEATED_NAME: &'static str = "Já existe uma categoria com este nome.";

    async fn insert(conn: &mut PgConnection, record: &Category) -> Result<(), sqlx::Error> {
        let data = record.data();
        sqlx::query(
            "INSERT INTO finance.categories \
             (workspace_id, book_id, id, version, name, entry_group, risk, external_reference) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&data.name)
        .bind(data.group.as_str())
        .bind(data.risk.map(Risk::as_str))
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(conn: &mut PgConnection, after: &Category) -> Result<(), sqlx::Error> {
        let data = after.data();
        sqlx::query(
            "UPDATE finance.categories SET version = $4, name = $5, entry_group = $6, risk = $7, \
             external_reference = $8, updated_at = now() \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3",
        )
        .bind(after.workspace_id())
        .bind(after.book_id())
        .bind(after.id())
        .bind(after.version())
        .bind(&data.name)
        .bind(data.group.as_str())
        .bind(data.risk.map(Risk::as_str))
        .bind(&data.external_reference)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn before_update(
        conn: &mut PgConnection,
        before: &Category,
        after: &Category,
        _today: Date,
    ) -> Result<(), UseCaseError> {
        let kind = |category: &Category| (category.data().group, category.data().risk);
        if kind(before) != kind(after)
            && is_used(conn, CATEGORY_USES, before.workspace_id(), before.id()).await?
        {
            return Err(UseCaseError::Refused(
                "Esta categoria tem lançamentos. O grupo e o risco não mudam, porque alterariam \
                 os totais passados."
                    .into(),
            ));
        }
        Ok(())
    }
}
