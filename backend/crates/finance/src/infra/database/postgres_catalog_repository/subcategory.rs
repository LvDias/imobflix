use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;

use super::StoredRecord;
use crate::enterprise::entities::{Subcategory, SubcategoryData};
use crate::infra::database::references::Reference;
use crate::infra::database::uses::{SUBCATEGORY_USES, is_used};

#[async_trait]
impl StoredRecord for SubcategoryData {
    const TABLE: &'static str = "subcategories";
    const REPEATED_NAME: &'static str = "Já existe uma subcategoria com este nome.";

    fn references(&self) -> Vec<Reference> {
        self.category_id
            .map(Reference::Category)
            .into_iter()
            .collect()
    }

    async fn insert(conn: &mut PgConnection, record: &Subcategory) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO finance.subcategories \
             (workspace_id, book_id, id, version, name, category_id) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .bind(&record.data().name)
        .bind(record.data().category_id)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn write(conn: &mut PgConnection, after: &Subcategory) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE finance.subcategories SET version = $4, name = $5, category_id = $6, \
             updated_at = now() WHERE workspace_id = $1 AND book_id = $2 AND id = $3",
        )
        .bind(after.workspace_id())
        .bind(after.book_id())
        .bind(after.id())
        .bind(after.version())
        .bind(&after.data().name)
        .bind(after.data().category_id)
        .execute(conn)
        .await
        .map(|_| ())
    }

    async fn before_update(
        conn: &mut PgConnection,
        before: &Subcategory,
        after: &Subcategory,
        _today: Date,
    ) -> Result<(), UseCaseError> {
        let moved = before.data().category_id != after.data().category_id;
        if moved && is_used(conn, SUBCATEGORY_USES, before.workspace_id(), before.id()).await? {
            return Err(UseCaseError::Refused(
                "Esta subcategoria tem lançamentos e não muda de categoria.".into(),
            ));
        }
        Ok(())
    }
}
