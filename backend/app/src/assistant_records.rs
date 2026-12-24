use std::collections::BTreeMap;

use assistant::{AssistantRecords, ConversationStatus, LinkedRecord, RecordKind, RecordsLock};
use async_trait::async_trait;
use customers::{LastAnonymized, RecordIds, RecordLock};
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
    ) -> Result<BTreeMap<LinkedRecord, ConversationStatus>, UseCaseError> {
        let [contacts, deals, books] = RecordKind::ALL.map(|kind| ids(records, kind));
        let customers = if contacts.is_empty() && deals.is_empty() {
            LastAnonymized::new()
        } else {
            let mut conn = self.pool.acquire().await?;
            let ids = RecordIds {
                contacts: &contacts,
                deals: &deals,
            };
            customers::records_seen(&mut conn, actor, ids).await?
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
                    Some(book) if book.is_open_in_chat => ConversationStatus::Open,
                    Some(_) => ConversationStatus::PersonalBooksOff,
                };
            }
            match customers.get(&record.id) {
                None => ConversationStatus::Unavailable,
                Some(at) if record.holds_erased_data(*at) => ConversationStatus::Anonymized,
                Some(_) => ConversationStatus::Open,
            }
        };
        Ok(records
            .iter()
            .map(|record| (*record, status_of(record)))
            .collect())
    }

    async fn has_personal_book(&self, actor: &Actor) -> Result<bool, UseCaseError> {
        self.finance.has_personal_book(actor).await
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
        let last_anonymized = match customers::lock_records(conn, workspace_id, ids).await? {
            RecordLock::Held(last_anonymized) => last_anonymized,
            RecordLock::Moved => return Ok(RecordsLock::Moved),
        };
        let is_outdated = |record: &LinkedRecord| {
            let at = last_anonymized.get(&record.id).copied().flatten();
            record.holds_erased_data(at)
        };
        Ok(if records.iter().any(is_outdated) {
            RecordsLock::Anonymized
        } else {
            RecordsLock::Held
        })
    }
}
