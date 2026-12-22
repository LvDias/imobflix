mod asset;
mod card_debt;
mod loan;
#[cfg(test)]
mod tests;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::postgres::PgRow;
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::entry_store::{claim_action, claimed_records};
use super::references::{Reference, hold_references};
use crate::application::action::Action;
use crate::application::position_data::PositionData;
use crate::application::repositories::traits::PositionRepository;
use crate::enterprise::entities::BookRecord;

const MAX_ACTIVE: i64 = 500;

pub struct PostgresPositionRepository {
    pool: PgPool,
}

impl PostgresPositionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
pub trait StoredPosition: PositionData {
    const TABLE: &'static str;
    const COLUMNS: &'static str;
    type Row: for<'r> FromRow<'r, PgRow> + TryInto<Self, Error = UseCaseError> + Send + Unpin;

    async fn insert(conn: &mut PgConnection, record: &BookRecord<Self>) -> Result<(), sqlx::Error>;

    async fn write(
        conn: &mut PgConnection,
        before: &BookRecord<Self>,
        after: &BookRecord<Self>,
    ) -> Result<u64, sqlx::Error>;

    async fn check_written(
        _conn: &mut PgConnection,
        _after: &BookRecord<Self>,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn check_removed(
        _conn: &mut PgConnection,
        _record: &BookRecord<Self>,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }
}

#[derive(FromRow)]
struct PositionRow<T> {
    id: Uuid,
    version: i32,
    #[sqlx(flatten)]
    data: T,
}

pub async fn read<D: StoredPosition>(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    book_id: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<BookRecord<D>>, UseCaseError> {
    sqlx::query_as::<_, PositionRow<D::Row>>(AssertSqlSafe(format!(
        "SELECT id, version, {} FROM finance.{} WHERE workspace_id = $1 AND book_id = $2 \
         AND ($3::uuid IS NULL OR id = $3) AND deleted_at IS NULL ORDER BY id",
        D::COLUMNS,
        D::TABLE
    )))
    .bind(workspace_id)
    .bind(book_id)
    .bind(id)
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|row| {
        let data = row.data.try_into()?;
        Ok(BookRecord::restore(
            row.id,
            workspace_id,
            book_id,
            data,
            row.version,
            false,
        ))
    })
    .collect()
}

async fn hold<D: PositionData>(
    conn: &mut PgConnection,
    record: &BookRecord<D>,
    known_card: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let card = record.data().card_id().filter(|id| known_card != Some(*id));
    let references = [
        Some(Reference::Book(record.book_id())),
        card.map(Reference::Card),
    ];
    hold_references(
        conn,
        record.workspace_id(),
        references.into_iter().flatten(),
    )
    .await
}

pub fn ensure_written<D: PositionData>(rows: u64) -> Result<(), UseCaseError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(UseCaseError::Conflict(D::ENTITY.as_str().into()))
    }
}

#[async_trait]
impl<D: StoredPosition> PositionRepository<D> for PostgresPositionRepository {
    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<BookRecord<D>>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        read(&mut conn, workspace_id, book_id, None).await
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BookRecord<D>>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        Ok(read(&mut conn, workspace_id, book_id, Some(id))
            .await?
            .pop())
    }

    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError> {
        let records = claimed_records(&self.pool, action).await?;
        Ok(records.and_then(|ids| ids.first().copied()))
    }

    async fn create(
        &self,
        record: &BookRecord<D>,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if let Some(previous) = claim_action(&mut tx, action, &[record.id()]).await? {
            return previous
                .first()
                .copied()
                .ok_or(UseCaseError::NotFound(D::ENTITY.as_str()));
        }
        hold(&mut tx, record, None).await?;
        let active: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{} \
             WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL",
            D::TABLE
        )))
        .bind(record.workspace_id())
        .bind(record.book_id())
        .fetch_one(&mut *tx)
        .await?;
        if active >= MAX_ACTIVE {
            return Err(UseCaseError::Refused(
                "Este livro já tem 500 registros nesta lista. Exclua algum antes de incluir outro."
                    .into(),
            ));
        }
        D::insert(&mut tx, record).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(record.id())
    }

    async fn update(
        &self,
        before: &BookRecord<D>,
        after: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, after, before.data().card_id()).await?;
        ensure_written::<D>(D::write(&mut tx, before, after).await?)?;
        D::check_written(&mut tx, after).await?;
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
        let removed = sqlx::query(AssertSqlSafe(format!(
            "UPDATE finance.{} SET deleted_at = now(), updated_at = now(), version = version + 1 \
             WHERE workspace_id = $1 AND book_id = $2 AND id = $3 AND version = $4 \
             AND deleted_at IS NULL",
            D::TABLE
        )))
        .bind(record.workspace_id())
        .bind(record.book_id())
        .bind(record.id())
        .bind(record.version())
        .execute(&mut *tx)
        .await?;
        ensure_written::<D>(removed.rows_affected())?;
        D::check_removed(&mut tx, record).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
