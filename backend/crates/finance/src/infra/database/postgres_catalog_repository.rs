mod account;
mod card;
mod category;
mod subcategory;
#[cfg(test)]
mod tests;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::Date;

use crate::application::catalog_data::CatalogData;
use crate::application::repositories::traits::CatalogRepository;
use crate::enterprise::entities::BookRecord;
use crate::infra::database::references::{Reference, hold_references};

pub struct PostgresCatalogRepository {
    pool: PgPool,
}

impl PostgresCatalogRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
pub trait StoredRecord: CatalogData {
    const TABLE: &'static str;
    const REPEATED_NAME: &'static str;

    fn references(&self) -> Vec<Reference> {
        Vec::new()
    }

    async fn insert(conn: &mut PgConnection, record: &BookRecord<Self>) -> Result<(), sqlx::Error>;

    async fn write(conn: &mut PgConnection, after: &BookRecord<Self>) -> Result<(), sqlx::Error>;

    async fn before_update(
        _conn: &mut PgConnection,
        _before: &BookRecord<Self>,
        _after: &BookRecord<Self>,
        _today: Date,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn before_removal(
        _conn: &mut PgConnection,
        _record: &BookRecord<Self>,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }
}

async fn hold<D: StoredRecord>(
    conn: &mut PgConnection,
    record: &BookRecord<D>,
) -> Result<(), UseCaseError> {
    let mut references = record.data().references();
    references.push(Reference::Book(record.book_id()));
    hold_references(conn, record.workspace_id(), references).await
}

async fn lock<D: StoredRecord>(
    conn: &mut PgConnection,
    record: &BookRecord<D>,
) -> Result<(), UseCaseError> {
    let locked = sqlx::query(AssertSqlSafe(format!(
        "SELECT 1 FROM finance.{} WHERE workspace_id = $1 AND book_id = $2 AND id = $3 \
         AND version = $4 AND deleted_at IS NULL FOR UPDATE",
        D::TABLE
    )))
    .bind(record.workspace_id())
    .bind(record.book_id())
    .bind(record.id())
    .bind(record.version())
    .fetch_optional(conn)
    .await?;
    locked
        .map(|_| ())
        .ok_or_else(|| UseCaseError::Conflict(D::ENTITY.as_str().into()))
}

fn repeated_name<D: StoredRecord>(error: sqlx::Error) -> UseCaseError {
    let is_name = error
        .as_database_error()
        .and_then(|error| error.constraint())
        .is_some_and(|constraint| constraint == format!("{}_name_key", D::TABLE));
    if is_name {
        UseCaseError::validation("name", D::REPEATED_NAME)
    } else {
        error.into()
    }
}

#[async_trait]
impl<D: StoredRecord> CatalogRepository<D> for PostgresCatalogRepository {
    async fn create(
        &self,
        record: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, record).await?;
        D::insert(&mut tx, record)
            .await
            .map_err(repeated_name::<D>)?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        before: &BookRecord<D>,
        after: &BookRecord<D>,
        today: Date,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, after).await?;
        lock(&mut tx, before).await?;
        D::before_update(&mut tx, before, after, today).await?;
        D::write(&mut tx, after).await.map_err(repeated_name::<D>)?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        record: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let book = Reference::Book(record.book_id());
        hold_references(&mut tx, record.workspace_id(), [book]).await?;
        lock(&mut tx, record).await?;
        D::before_removal(&mut tx, record).await?;
        sqlx::query(AssertSqlSafe(format!(
            "UPDATE finance.{} SET deleted_at = now(), updated_at = now(), version = version + 1 \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3",
            D::TABLE
        )))
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
