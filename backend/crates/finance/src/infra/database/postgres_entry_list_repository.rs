use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use sqlx::PgPool;
use sqlx::postgres::{PgArguments, Postgres};
use sqlx::query::QueryAs;
use uuid::Uuid;

use super::entry_store::{EntryRow, claimed_records, entry_columns};
use crate::application::action::Action;
use crate::application::repositories::traits::{EntryFilter, EntryListRepository, EntryPage};
use crate::enterprise::entities::{Entry, Installment};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus, PaymentMethod};

pub struct PostgresEntryListRepository {
    pool: PgPool,
}

impl PostgresEntryListRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

macro_rules! filtered_entries {
    () => {
        " FROM finance.entries AS entry \
         WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL \
         AND entry_date BETWEEN $3 AND $4 \
         AND (cardinality($5::text[]) = 0 OR entry_group = ANY ($5)) \
         AND (cardinality($6::text[]) = 0 OR status = ANY ($6)) \
         AND ($7::uuid IS NULL OR category_id = $7) \
         AND ($8::uuid IS NULL OR subcategory_id = $8) \
         AND ($9::text IS NULL OR payment_method = $9) \
         AND ($10::uuid IS NULL OR account_id = $10) \
         AND ($11::uuid IS NULL OR card_id = $11) \
         AND ($12::uuid IS NULL OR (origin IN ('commission', 'commission_share') \
              AND origin_id = $12)) \
         AND ($15::uuid IS NULL OR (origin = 'commission' AND status = 'pending' \
              AND entry_group IN ('income', 'redemption', 'contribution') \
              AND transfer_id IS NULL AND (account_id = $15 OR account_id IS NULL))) \
         AND ($13::text IS NULL OR (finance.search_key($13) <> '' \
              AND strpos(search_text, finance.search_key($13)) > 0 \
              AND NOT EXISTS (SELECT 1 FROM finance.entries AS side \
                  WHERE side.workspace_id = $1 AND side.transfer_id = entry.transfer_id \
                  AND side.book_id <> ALL ($14)))) "
    };
}

fn filtered<'q, O>(
    query: QueryAs<'q, Postgres, O, PgArguments>,
    workspace_id: Uuid,
    book_id: Uuid,
    filter: &'q EntryFilter,
) -> QueryAs<'q, Postgres, O, PgArguments> {
    let groups: Vec<&str> = filter.groups.iter().map(|group| group.as_str()).collect();
    let statuses: Vec<&str> = filter
        .statuses
        .iter()
        .map(|status| status.as_str())
        .collect();
    let search = filter.search.as_ref();
    query
        .bind(workspace_id)
        .bind(book_id)
        .bind(filter.first_day)
        .bind(filter.last_day)
        .bind(groups)
        .bind(statuses)
        .bind(filter.category_id)
        .bind(filter.subcategory_id)
        .bind(filter.payment_method.map(PaymentMethod::as_str))
        .bind(filter.account_id)
        .bind(filter.card_id)
        .bind(filter.commission_id)
        .bind(search.map(|search| search.text.as_str()))
        .bind(search.map_or(&[][..], |search| &search.visible_books))
        .bind(filter.awaited_in)
}

#[async_trait]
impl EntryListRepository for PostgresEntryListRepository {
    async fn registered_by(&self, action: &Action) -> Result<Option<Vec<Uuid>>, UseCaseError> {
        claimed_records(&self.pool, action).await
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        filter: &EntryFilter,
        page: PageRequest,
    ) -> Result<EntryPage, UseCaseError> {
        let groups: Vec<(String, i64, i64)> = filtered(
            sqlx::query_as(concat!(
                "SELECT entry_group, count(*), \
                 coalesce(sum(amount_cents) FILTER (WHERE status <> $16), 0)::bigint",
                filtered_entries!(),
                "GROUP BY entry_group"
            )),
            workspace_id,
            book_id,
            filter,
        )
        .bind(EntryStatus::Cancelled.as_str())
        .fetch_all(&self.pool)
        .await?;
        let entries = filtered(
            sqlx::query_as::<_, EntryRow>(concat!(
                "SELECT ",
                entry_columns!(),
                filtered_entries!(),
                "ORDER BY entry_date DESC, id DESC LIMIT $16 OFFSET $17"
            )),
            workspace_id,
            book_id,
            filter,
        )
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<Vec<Entry>, UseCaseError>>()?;
        Ok(EntryPage {
            entries,
            total: groups
                .iter()
                .map(|(_, count, _)| count.unsigned_abs())
                .sum(),
            counted_totals: groups
                .iter()
                .map(|(group, _, cents)| Ok((EntryGroup::parse(group)?, *cents)))
                .collect::<Result<_, UseCaseError>>()?,
        })
    }

    async fn installments_from(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        first: Installment,
    ) -> Result<Vec<Entry>, UseCaseError> {
        sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT ",
            entry_columns!(),
            " FROM finance.entries WHERE workspace_id = $1 AND book_id = $2 \
             AND installment_series_id = $3 AND installment_number >= $4 \
             AND deleted_at IS NULL ORDER BY installment_number, id"
        ))
        .bind(workspace_id)
        .bind(book_id)
        .bind(first.series_id)
        .bind(first.number.cast_signed())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn transfers_with_hidden_side(
        &self,
        workspace_id: Uuid,
        visible_books: &[Uuid],
        transfer_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT transfer_id FROM finance.entries \
             WHERE workspace_id = $1 AND transfer_id = ANY ($2) AND book_id <> ALL ($3)",
        )
        .bind(workspace_id)
        .bind(transfer_ids)
        .bind(visible_books)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests;
