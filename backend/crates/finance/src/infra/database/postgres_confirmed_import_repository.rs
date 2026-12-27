use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::entry_store::{EntryRow, entry_columns, write_entries};
use super::postgres_statement_import_repository::hold_book;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{ConfirmedImportRepository, ImportUndoing};
use crate::enterprise::entities::{ConfirmedImport, ImportedEntry, PreviousEntry, StatementImport};
use crate::enterprise::value_objects::Amount;

pub struct PostgresConfirmedImportRepository {
    pool: PgPool,
}

impl PostgresConfirmedImportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

macro_rules! confirmed_imports {
    () => {
        "SELECT done.id, done.account_id, done.created_at, done.undone_at, kept.created, \
         kept.settled FROM finance.confirmed_imports AS done CROSS JOIN LATERAL (SELECT \
         count(*) FILTER (WHERE previous_on IS NULL) AS created, \
         count(*) FILTER (WHERE previous_on IS NOT NULL) AS settled \
         FROM finance.confirmed_import_entries WHERE import_id = done.id) AS kept \
         WHERE done.workspace_id = $1 AND done.book_id = $2"
    };
}

#[derive(sqlx::FromRow)]
struct ConfirmedImportRow {
    id: Uuid,
    account_id: Uuid,
    created_at: OffsetDateTime,
    undone_at: Option<OffsetDateTime>,
    created: i64,
    settled: i64,
}

impl ConfirmedImportRow {
    fn of(self, workspace_id: Uuid, book_id: Uuid) -> Result<ConfirmedImport, UseCaseError> {
        let count = |count: i64| {
            usize::try_from(count).map_err(|error| UseCaseError::Internal(error.to_string()))
        };
        Ok(ConfirmedImport {
            id: self.id,
            workspace_id,
            book_id,
            account_id: self.account_id,
            confirmed_at: self.created_at,
            undone_at: self.undone_at,
            created: count(self.created)?,
            settled: count(self.settled)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct ImportedEntryRow {
    #[sqlx(flatten)]
    entry: EntryRow,
    is_removed: bool,
    entry_version: i32,
    has_commission_changed: bool,
    previous_on: Option<Date>,
    previous_account_id: Option<Uuid>,
    previous_amount_cents: Option<i64>,
}

impl TryFrom<ImportedEntryRow> for ImportedEntry {
    type Error = UseCaseError;

    fn try_from(row: ImportedEntryRow) -> Result<Self, Self::Error> {
        let previous = match (row.previous_on, row.previous_amount_cents) {
            (Some(date), Some(amount)) => Some(PreviousEntry {
                date,
                account_id: row.previous_account_id,
                amount: Amount::new("amount", amount)?,
            }),
            _ => None,
        };
        Ok(Self {
            entry: row.entry.try_into()?,
            is_removed: row.is_removed,
            version: row.entry_version,
            has_commission_changed: row.has_commission_changed,
            previous,
        })
    }
}

/// After the entries were written, and before the lines they came from are replaced.
pub(super) async fn record(
    conn: &mut PgConnection,
    statement: &StatementImport,
    batch: &EntryBatch,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO finance.confirmed_imports (id, workspace_id, book_id, account_id) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(statement.id)
    .bind(statement.workspace_id)
    .bind(statement.book_id)
    .bind(statement.account_id)
    .execute(&mut *conn)
    .await?;
    let settled = || batch.updated().iter().map(|(before, _)| before);
    let ids: Vec<Uuid> = settled().map(|entry| entry.id()).collect();
    let days: Vec<Date> = settled().map(|entry| entry.data().date).collect();
    let accounts: Vec<Option<Uuid>> = settled().map(|entry| entry.data().account_id).collect();
    let amounts: Vec<i64> = settled().map(|entry| entry.data().amount.cents()).collect();
    sqlx::query(
        "INSERT INTO finance.confirmed_import_entries \
         (import_id, entry_id, workspace_id, book_id, entry_version, commission_version, \
         previous_on, previous_account_id, previous_amount_cents, line_account_id, line_bank_id, \
         line_posted_on, line_signed_cents) \
         SELECT $1, entry.id, entry.workspace_id, entry.book_id, entry.version, \
         commission.version, earlier.entry_date, earlier.account_id, earlier.amount_cents, \
         line.account_id, line.bank_id, line.posted_on, line.signed_cents \
         FROM finance.entries AS entry \
         LEFT JOIN unnest($4::uuid[], $5::date[], $6::uuid[], $7::bigint[]) \
         AS earlier (entry_id, entry_date, account_id, amount_cents) ON earlier.entry_id = entry.id \
         LEFT JOIN finance.commissions AS commission ON entry.origin = 'commission' \
         AND commission.workspace_id = entry.workspace_id AND commission.id = entry.origin_id \
         LEFT JOIN finance.imported_lines AS line \
         ON line.workspace_id = entry.workspace_id AND line.entry_id = entry.id \
         WHERE entry.workspace_id = $2 AND entry.id = ANY ($3)",
    )
    .bind(statement.id)
    .bind(statement.workspace_id)
    .bind(batch.saved_ids())
    .bind(ids)
    .bind(days)
    .bind(accounts)
    .bind(amounts)
    .execute(conn)
    .await?;
    Ok(())
}

async fn read(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    book_id: Uuid,
    id: Uuid,
) -> Result<Option<(ConfirmedImport, Vec<ImportedEntry>)>, UseCaseError> {
    let import =
        sqlx::query_as::<_, ConfirmedImportRow>(concat!(confirmed_imports!(), " AND done.id = $3"))
            .bind(workspace_id)
            .bind(book_id)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some(import) = import else {
        return Ok(None);
    };
    let entries = sqlx::query_as::<_, ImportedEntryRow>(concat!(
        "SELECT ",
        entry_columns!(),
        ", is_removed, entry_version, has_commission_changed, previous_on, previous_account_id, \
         previous_amount_cents FROM (SELECT entries.*, entries.deleted_at IS NOT NULL AS is_removed, \
         kept.entry_version, kept.previous_on, kept.previous_account_id, \
         kept.previous_amount_cents, \
         kept.commission_version IS DISTINCT FROM commission.version AS has_commission_changed \
         FROM finance.confirmed_import_entries AS kept JOIN finance.entries AS entries \
         ON entries.workspace_id = kept.workspace_id AND entries.id = kept.entry_id \
         LEFT JOIN finance.commissions AS commission ON entries.origin = 'commission' \
         AND commission.workspace_id = entries.workspace_id AND commission.id = entries.origin_id \
         WHERE kept.workspace_id = $1 AND kept.book_id = $2 AND kept.import_id = $3) AS found \
         ORDER BY entry_date, id"
    ))
    .bind(workspace_id)
    .bind(book_id)
    .bind(id)
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(TryInto::try_into)
    .collect::<Result<Vec<ImportedEntry>, UseCaseError>>()?;
    Ok(Some((import.of(workspace_id, book_id)?, entries)))
}

#[async_trait]
impl ConfirmedImportRepository for PostgresConfirmedImportRepository {
    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<ConfirmedImport>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.confirmed_imports \
             WHERE workspace_id = $1 AND book_id = $2",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_one(&self.pool)
        .await?;
        let imports = sqlx::query_as::<_, ConfirmedImportRow>(concat!(
            confirmed_imports!(),
            " ORDER BY done.created_at DESC, done.id DESC LIMIT $3 OFFSET $4"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| row.of(workspace_id, book_id))
        .collect::<Result<Vec<_>, UseCaseError>>()?;
        Ok((imports, total.unsigned_abs()))
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(ConfirmedImport, Vec<ImportedEntry>)>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        read(&mut conn, workspace_id, book_id, id).await
    }

    async fn undo(&self, undoing: &ImportUndoing<'_>) -> Result<(), UseCaseError> {
        let ConfirmedImport {
            id,
            workspace_id,
            book_id,
            ..
        } = *undoing.import;
        let mut tx = self.pool.begin().await?;
        hold_book(&mut tx, workspace_id, book_id).await?;
        let is_as_read =
            read(&mut tx, workspace_id, book_id, id)
                .await?
                .is_some_and(|(import, entries)| {
                    import == *undoing.import && entries == undoing.entries
                });
        if !is_as_read {
            return Err(UseCaseError::Conflict("statement import".into()));
        }
        write_entries(&mut tx, undoing.batch).await?;
        sqlx::query(
            "DELETE FROM finance.imported_lines AS line \
             USING finance.confirmed_import_entries AS kept \
             WHERE kept.workspace_id = $1 AND kept.import_id = $2 \
             AND line.workspace_id = kept.workspace_id AND line.entry_id = kept.entry_id",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO finance.imported_lines \
             (workspace_id, book_id, account_id, entry_id, bank_id, posted_on, signed_cents) \
             SELECT workspace_id, book_id, line_account_id, entry_id, line_bank_id, \
             line_posted_on, line_signed_cents FROM finance.confirmed_import_entries \
             WHERE workspace_id = $1 AND import_id = $2 AND line_bank_id IS NOT NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE finance.confirmed_imports SET undone_at = now() \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, undoing.event).await?;
        tx.commit().await?;
        Ok(())
    }
}
