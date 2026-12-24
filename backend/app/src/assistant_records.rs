use assistant::{AssistantRecords, ConversationStatus, LinkedRecord, RecordKind, RecordsLock};
use async_trait::async_trait;
use customers::{RecordAccess, RecordIds, RecordLock};
use finance::FinanceContext;
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub struct AccountRecords {
    pub pool: PgPool,
    pub finance: FinanceContext,
}

fn ids(records: &[LinkedRecord], kind: RecordKind) -> Vec<Uuid> {
    let of_kind = records.iter().filter(|record| record.kind == kind);
    of_kind.map(|record| record.id).collect()
}

#[async_trait]
impl AssistantRecords for AccountRecords {
    async fn status(
        &self,
        actor: &Actor,
        records: &[LinkedRecord],
    ) -> Result<Vec<(LinkedRecord, ConversationStatus)>, UseCaseError> {
        let [contacts, deals, books] = RecordKind::ALL.map(|kind| ids(records, kind));
        let customers = if contacts.is_empty() && deals.is_empty() {
            Vec::new()
        } else {
            let mut conn = self.pool.acquire().await?;
            let ids = RecordIds {
                contacts: &contacts,
                deals: &deals,
            };
            customers::record_access(&mut conn, actor, ids).await?
        };
        let books = if books.is_empty() {
            Vec::new()
        } else {
            self.finance.books_seen(actor, &books).await?
        };
        let status_of = |record: &LinkedRecord| {
            if record.kind == RecordKind::Book {
                let book = books.iter().find(|book| book.id == record.id);
                return match book {
                    None => ConversationStatus::Unavailable,
                    Some(book) if book.is_personal => ConversationStatus::ReadOnly,
                    Some(_) => ConversationStatus::Open,
                };
            }
            match customers.iter().find(|(id, _)| *id == record.id) {
                Some((_, RecordAccess::Visible)) => ConversationStatus::Open,
                Some((_, RecordAccess::Anonymized)) => ConversationStatus::ReadOnly,
                Some((_, RecordAccess::Hidden)) | None => ConversationStatus::Unavailable,
            }
        };
        Ok(records
            .iter()
            .map(|record| (*record, status_of(record)))
            .collect())
    }

    async fn lock(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        records: &[LinkedRecord],
    ) -> Result<RecordsLock, UseCaseError> {
        let [contacts, deals] =
            [RecordKind::Contact, RecordKind::Deal].map(|kind| ids(records, kind));
        let ids = RecordIds {
            contacts: &contacts,
            deals: &deals,
        };
        Ok(
            match customers::lock_records(conn, workspace_id, ids).await? {
                RecordLock::Held => RecordsLock::Held,
                RecordLock::Anonymized => RecordsLock::Anonymized,
                RecordLock::Moved => RecordsLock::Moved,
            },
        )
    }
}
