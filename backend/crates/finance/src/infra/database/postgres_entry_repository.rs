use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::entry_store::{EntryRow, claim_action, entry_columns, write_entries};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{
    Account, AccountData, BookCatalog, BookRecord, Card, CardData, Category, CategoryData, Entry,
    Subcategory, SubcategoryData,
};
use crate::enterprise::value_objects::{Amount, BillingDay, EntryGroup, LastDigits, Risk};

pub struct PostgresEntryRepository {
    pool: PgPool,
}

impl PostgresEntryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct CategoryRow {
    id: Uuid,
    name: String,
    entry_group: String,
    risk: Option<String>,
    external_reference: Option<String>,
    version: i32,
    removed: bool,
}

#[derive(sqlx::FromRow)]
struct SubcategoryRow {
    id: Uuid,
    category_id: Option<Uuid>,
    name: String,
    version: i32,
    removed: bool,
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: Uuid,
    name: String,
    bank: Option<String>,
    last_digits: Option<String>,
    version: i32,
    removed: bool,
}

#[derive(sqlx::FromRow)]
struct CardRow {
    id: Uuid,
    name: String,
    limit_cents: i64,
    closing_day: i16,
    due_day: i16,
    last_digits: Option<String>,
    external_reference: Option<String>,
    version: i32,
    removed: bool,
}

fn last_digits(value: Option<String>) -> Result<Option<LastDigits>, UseCaseError> {
    value.as_deref().map(LastDigits::parse).transpose()
}

#[async_trait]
impl EntryRepository for PostgresEntryRepository {
    async fn catalog(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<BookCatalog, UseCaseError> {
        let categories = sqlx::query_as::<_, CategoryRow>(
            "SELECT id, name, entry_group, risk, external_reference, version, \
             deleted_at IS NOT NULL AS removed FROM finance.categories \
             WHERE workspace_id = $1 AND book_id = $2 ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            let data = CategoryData {
                name: row.name,
                group: EntryGroup::parse(&row.entry_group)?,
                risk: row.risk.as_deref().map(Risk::parse).transpose()?,
                external_reference: row.external_reference,
            };
            Ok(BookRecord::restore(
                row.id,
                workspace_id,
                book_id,
                data,
                row.version,
                row.removed,
            ))
        })
        .collect::<Result<Vec<Category>, UseCaseError>>()?;
        let subcategories = sqlx::query_as::<_, SubcategoryRow>(
            "SELECT id, category_id, name, version, deleted_at IS NOT NULL AS removed \
             FROM finance.subcategories \
             WHERE workspace_id = $1 AND book_id = $2 ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            let data = SubcategoryData {
                category_id: row.category_id,
                name: row.name,
            };
            BookRecord::restore(
                row.id,
                workspace_id,
                book_id,
                data,
                row.version,
                row.removed,
            )
        })
        .collect::<Vec<Subcategory>>();
        let accounts = sqlx::query_as::<_, AccountRow>(
            "SELECT id, name, bank, last_digits, version, deleted_at IS NOT NULL AS removed \
             FROM finance.accounts \
             WHERE workspace_id = $1 AND book_id = $2 ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            let data = AccountData {
                name: row.name,
                bank: row.bank,
                last_digits: last_digits(row.last_digits)?,
            };
            Ok(BookRecord::restore(
                row.id,
                workspace_id,
                book_id,
                data,
                row.version,
                row.removed,
            ))
        })
        .collect::<Result<Vec<Account>, UseCaseError>>()?;
        let cards = sqlx::query_as::<_, CardRow>(
            "SELECT id, name, limit_cents, closing_day, due_day, last_digits, external_reference, \
             version, deleted_at IS NOT NULL AS removed FROM finance.cards \
             WHERE workspace_id = $1 AND book_id = $2 ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            let data = CardData {
                name: row.name,
                limit: Amount::new("limit", row.limit_cents)?,
                closing_day: BillingDay::new("closing_day", row.closing_day.into())?,
                due_day: BillingDay::new("due_day", row.due_day.into())?,
                last_digits: last_digits(row.last_digits)?,
                external_reference: row.external_reference,
            };
            Ok(BookRecord::restore(
                row.id,
                workspace_id,
                book_id,
                data,
                row.version,
                row.removed,
            ))
        })
        .collect::<Result<Vec<Card>, UseCaseError>>()?;
        Ok(BookCatalog {
            workspace_id,
            book_id,
            categories,
            subcategories,
            accounts,
            cards,
        })
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 AND id = ANY ($3) \
             AND deleted_at IS NULL ORDER BY entry_date, id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn create(&self, batch: &EntryBatch, action: &Action) -> Result<Vec<Uuid>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let ids = batch.created_ids();
        if let Some(previous) = claim_action(&mut tx, action, &ids).await? {
            return Ok(previous);
        }
        write_entries(&mut tx, batch).await?;
        tx.commit().await?;
        Ok(ids)
    }

    async fn save(&self, batch: &EntryBatch) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        write_entries(&mut tx, batch).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
