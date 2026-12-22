pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod settle;
pub mod update;

use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{EntryListRepository, EntryRepository};
use crate::enterprise::entities::{BookRecord, BookRecordData, Entry, EntryData, EntryRecord};
use crate::enterprise::value_objects::{Amount, EntryStatus, Frequency, PaymentMethod};

const HIDDEN_TRANSFER: &str = "Transferência com outro livro";

pub struct EntryFields {
    pub date: Date,
    pub description: String,
    pub category_id: Uuid,
    pub subcategory_id: Option<Uuid>,
    pub payment_method: PaymentMethod,
    pub account_id: Option<Uuid>,
    pub card_id: Option<Uuid>,
    pub amount: Amount,
    pub status: EntryStatus,
    pub frequency: Frequency,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDetails {
    pub entry: Entry,
    pub category: String,
    pub subcategory: Option<String>,
    pub account: Option<String>,
    pub card: Option<String>,
    pub is_linked: bool,
    pub has_hidden_side: bool,
}

#[derive(Clone)]
pub struct EntryDesk {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    entry_list_repository: Arc<dyn EntryListRepository>,
}

impl EntryDesk {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        entry_list_repository: Arc<dyn EntryListRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            entry_list_repository,
        }
    }

    async fn find(&self, actor: &Actor, book_id: Uuid, id: Uuid) -> Result<Entry, UseCaseError> {
        self.book_access.open(actor, book_id).await?;
        self.entry_repository
            .find(actor.workspace_id(), book_id, &[id])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("entry"))
    }

    async fn find_to_change(
        &self,
        actor: &Actor,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Entry, UseCaseError> {
        let entry = self.find(actor, book_id, id).await?;
        let hidden = self.hidden_transfers(actor, std::slice::from_ref(&entry));
        if !hidden.await?.is_empty() {
            return Err(UseCaseError::Forbidden);
        }
        Ok(entry)
    }

    async fn visible_books(&self, actor: &Actor) -> Result<Vec<Uuid>, UseCaseError> {
        let books = self.book_access.list(actor).await?;
        Ok(books.iter().map(|book| book.id()).collect())
    }

    async fn hidden_transfers(
        &self,
        actor: &Actor,
        entries: &[Entry],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let transfer_ids: Vec<Uuid> = entries
            .iter()
            .filter_map(|entry| entry.data().transfer_id)
            .collect();
        if transfer_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let visible_books = self.visible_books(actor).await?;
        let hidden = self
            .entry_list_repository
            .transfers_with_hidden_side(actor.workspace_id(), &visible_books, &transfer_ids)
            .await?;
        Ok(hidden.into_iter().collect())
    }

    async fn details(
        &self,
        actor: &Actor,
        book_id: Uuid,
        entries: Vec<Entry>,
    ) -> Result<Vec<EntryDetails>, UseCaseError> {
        let hidden = self.hidden_transfers(actor, &entries).await?;
        let catalog = self
            .entry_repository
            .catalog(actor.workspace_id(), book_id)
            .await?;
        entries
            .into_iter()
            .map(|entry| {
                let data = entry.data();
                let has_hidden_side = data.transfer_id.is_some_and(|id| hidden.contains(&id));
                Ok(EntryDetails {
                    category: name(catalog.category(data.category_id), |data| &data.name)?,
                    subcategory: data
                        .subcategory_id
                        .map(|id| name(catalog.subcategory(id), |data| &data.name))
                        .transpose()?,
                    account: data
                        .account_id
                        .map(|id| name(catalog.account(id), |data| &data.name))
                        .transpose()?,
                    card: data
                        .card_id
                        .map(|id| name(catalog.card(id), |data| &data.name))
                        .transpose()?,
                    is_linked: entry.is_linked(),
                    has_hidden_side,
                    entry: if has_hidden_side {
                        without_other_side(&entry)
                    } else {
                        entry
                    },
                })
            })
            .collect()
    }

    async fn details_of(
        &self,
        actor: &Actor,
        book_id: Uuid,
        entry: Entry,
    ) -> Result<EntryDetails, UseCaseError> {
        self.details(actor, book_id, vec![entry])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("entry"))
    }

    async fn save_change(
        &self,
        actor: &Actor,
        before: Entry,
        after: Entry,
    ) -> Result<EntryDetails, UseCaseError> {
        let (book_id, id) = (before.book_id(), before.id());
        let batch = EntryBatch::new(actor).update(before, after);
        self.entry_repository.save(&batch).await?;
        let saved = self.find(actor, book_id, id).await?;
        self.details_of(actor, book_id, saved).await
    }
}

fn name<D: BookRecordData>(
    record: Option<&BookRecord<D>>,
    name: fn(&D) -> &String,
) -> Result<String, UseCaseError> {
    record
        .map(|record| name(record.data()).clone())
        .ok_or_else(|| UseCaseError::Internal("entry reference without a record".into()))
}

fn without_other_side(entry: &Entry) -> Entry {
    Entry::restore(EntryRecord {
        id: entry.id(),
        workspace_id: entry.workspace_id(),
        book_id: entry.book_id(),
        group: entry.group(),
        installment: entry.installment(),
        version: entry.version(),
        data: EntryData {
            description: HIDDEN_TRANSFER.into(),
            note: None,
            external_reference: None,
            transfer_id: None,
            ..entry.data().clone()
        },
    })
}

fn ensure_version(entry: &Entry, expected_version: i32) -> Result<(), UseCaseError> {
    if entry.version() == expected_version {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("entry".into()))
    }
}

fn changed_at_its_origin(entry: &Entry) -> UseCaseError {
    let message = if entry.data().invoice_payment_id.is_some() {
        "Esta fatura está paga. Desfaça o pagamento para alterar."
    } else {
        "Este lançamento foi criado por outra ação. Altere ou desfaça por lá."
    };
    UseCaseError::Refused(message.into())
}

#[cfg(test)]
mod scene;
