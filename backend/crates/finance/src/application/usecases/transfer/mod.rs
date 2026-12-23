pub mod get;
pub mod pair;
pub mod register;
pub mod register_missing_side;
pub mod register_personal_money;
pub mod remove;
pub mod unpair;
pub mod update;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::entry_details::EntryDetails;
use crate::application::repositories::traits::{
    EntryRepository, TransferRepository, TransferWrite,
};
use crate::enterprise::entities::{Book, BookCatalog, Entry, EntryData, Transfer};
use crate::enterprise::value_objects::{
    Amount, EntryGroup, EntryOrigin, EntryStatus, Frequency, PaymentMethod,
};

#[derive(Debug, Clone, Copy)]
pub struct SideFields {
    pub category_id: Uuid,
    pub subcategory_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewSide {
    pub book_id: Uuid,
    pub fields: SideFields,
}

#[derive(Debug, Clone, Copy)]
pub struct EntryToPair {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferSide {
    pub book: Book,
    pub entry: EntryDetails,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferDetails {
    pub id: Uuid,
    pub version: String,
    pub sender: Option<TransferSide>,
    pub receiver: TransferSide,
    pub expense: Option<TransferSide>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Sender,
    Receiver,
    Expense,
}

impl Part {
    fn field(self, field: &str) -> String {
        let part = match self {
            Self::Sender => "sender",
            Self::Receiver => "receiver",
            Self::Expense => "expense",
        };
        format!("{part}.{field}")
    }

    fn name(self, error: UseCaseError) -> UseCaseError {
        match error {
            UseCaseError::Validation {
                field: Some(field),
                message,
            } if ["category", "subcategory", "account"].contains(&field.as_str()) => {
                UseCaseError::Validation {
                    field: Some(self.field(&field)),
                    message,
                }
            }
            error => error,
        }
    }

    fn ensure_group(self, entry: &Entry, accepted: &[EntryGroup]) -> Result<(), UseCaseError> {
        if accepted.contains(&entry.group()) {
            return Ok(());
        }
        let message = match self {
            Self::Sender => "Escolha uma categoria de Retirada ou Gasto.",
            Self::Receiver => "Escolha uma categoria de Aporte ou Receita.",
            Self::Expense => "Escolha uma categoria de Gasto.",
        };
        Err(UseCaseError::validation(&self.field("category"), message))
    }
}

struct NewEntry {
    transfer_id: Uuid,
    date: Date,
    amount: Amount,
    status: EntryStatus,
    payment_method: PaymentMethod,
    description: String,
}

impl NewEntry {
    fn build(
        &self,
        part: Part,
        catalog: &BookCatalog,
        fields: SideFields,
        note: Option<String>,
    ) -> Result<Entry, UseCaseError> {
        let data = EntryData {
            date: self.date,
            description: self.description.clone(),
            category_id: fields.category_id,
            subcategory_id: fields.subcategory_id,
            payment_method: self.payment_method,
            account_id: fields.account_id,
            card_id: None,
            amount: self.amount,
            status: self.status,
            frequency: Frequency::Once,
            note,
            external_reference: None,
            origin: EntryOrigin::Transfer,
            transfer_id: Some(self.transfer_id),
            invoice_payment_id: None,
        };
        Entry::new(catalog, data).map_err(|error| part.name(error))
    }
}

struct Unpaired {
    entry: Entry,
    transfer: Option<Transfer>,
}

#[derive(Clone)]
pub struct TransferDesk {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    transfer_repository: Arc<dyn TransferRepository>,
}

impl TransferDesk {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        transfer_repository: Arc<dyn TransferRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            transfer_repository,
        }
    }

    async fn find(&self, actor: &Actor, id: Uuid) -> Result<(Transfer, Vec<Book>), UseCaseError> {
        let books = self.book_access.list(actor).await?;
        let entries = self
            .transfer_repository
            .entries_of(actor.workspace_id(), &[id])
            .await?;
        let is_open = |entry: &Entry| books.iter().any(|book| book.id() == entry.book_id());
        if !entries.iter().any(is_open) {
            return Err(UseCaseError::NotFound("transfer"));
        }
        if !entries.iter().all(is_open) {
            return Err(UseCaseError::Forbidden);
        }
        Ok((Transfer::restore(id, entries)?, books))
    }

    async fn find_to_change(
        &self,
        actor: &Actor,
        id: Uuid,
        version: &str,
    ) -> Result<(Transfer, Vec<Book>), UseCaseError> {
        let (transfer, books) = self.find(actor, id).await?;
        if transfer.version() != version {
            return Err(UseCaseError::Conflict("transfer".into()));
        }
        Ok((transfer, books))
    }

    async fn catalog(&self, actor: &Actor, book_id: Uuid) -> Result<BookCatalog, UseCaseError> {
        self.entry_repository
            .catalog(actor.workspace_id(), book_id)
            .await
    }

    async fn details(
        &self,
        actor: &Actor,
        transfer: &Transfer,
        books: &[Book],
    ) -> Result<TransferDetails, UseCaseError> {
        let side = async |entry: Option<&Entry>| -> Result<Option<TransferSide>, UseCaseError> {
            let Some(entry) = entry else {
                return Ok(None);
            };
            let mut known = books.iter();
            let book = known
                .find(|book| book.id() == entry.book_id())
                .ok_or(UseCaseError::Forbidden)?;
            let catalog = self.catalog(actor, book.id()).await?;
            Ok(Some(TransferSide {
                book: book.clone(),
                entry: EntryDetails::new(&catalog, entry.clone(), false)?,
            }))
        };
        Ok(TransferDetails {
            id: transfer.id(),
            version: transfer.version(),
            sender: side(transfer.sender()).await?,
            receiver: side(Some(transfer.receiver()))
                .await?
                .ok_or(UseCaseError::NotFound("transfer"))?,
            expense: side(transfer.expense()).await?,
        })
    }

    async fn read(&self, actor: &Actor, id: Uuid) -> Result<TransferDetails, UseCaseError> {
        let (transfer, books) = self.find(actor, id).await?;
        self.details(actor, &transfer, &books).await
    }

    async fn write(
        &self,
        id: Uuid,
        known: Option<&Transfer>,
        batch: EntryBatch,
        action: Option<&Action>,
    ) -> Result<Uuid, UseCaseError> {
        let known_entries = known
            .into_iter()
            .flat_map(Transfer::entries)
            .map(Entry::id)
            .collect();
        self.transfer_repository
            .write(&TransferWrite {
                id,
                known_entries,
                batch: &batch,
                action,
            })
            .await
    }

    async fn unpaired(&self, actor: &Actor, chosen: EntryToPair) -> Result<Unpaired, UseCaseError> {
        let entry = self
            .entry_repository
            .find(actor.workspace_id(), chosen.book_id, &[chosen.id])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("entry"))?;
        let transfer = match entry.data().transfer_id {
            None => None,
            Some(id) => {
                let entries = self
                    .transfer_repository
                    .entries_of(actor.workspace_id(), &[id])
                    .await?;
                if !entries.iter().any(|side| side.id() == entry.id()) {
                    return Err(UseCaseError::Conflict("entry".into()));
                }
                let transfer = Transfer::restore(id, entries)?;
                if transfer.sender().is_some() || transfer.receiver().id() != entry.id() {
                    return Err(UseCaseError::Refused("Este lançamento já tem par.".into()));
                }
                Some(transfer)
            }
        };
        if entry.version() != chosen.version {
            return Err(UseCaseError::Conflict("entry".into()));
        }
        if entry.data().status == EntryStatus::Cancelled {
            return Err(UseCaseError::Refused(
                "Um lançamento cancelado não tem par.".into(),
            ));
        }
        Ok(Unpaired { entry, transfer })
    }

    async fn linked(
        &self,
        actor: &Actor,
        entry: &Entry,
        transfer_id: Option<Uuid>,
    ) -> Result<Entry, UseCaseError> {
        let catalog = self.catalog(actor, entry.book_id()).await?;
        let data = EntryData {
            transfer_id,
            ..entry.data().clone()
        };
        entry.changed(&catalog, entry.version(), data)
    }
}

fn ensure_different_books(one: Uuid, other: Uuid) -> Result<(), UseCaseError> {
    if one == other {
        return Err(UseCaseError::validation(
            "book",
            "Escolha dois livros diferentes. Mover dinheiro entre contas do mesmo livro não muda \
             seus totais.",
        ));
    }
    Ok(())
}

fn ensure_controlled_here(transfer: &Transfer) -> Result<(), UseCaseError> {
    if transfer.is_controlled_elsewhere() {
        return Err(UseCaseError::Refused(
            "Um dos lados vem de uma cobrança, de um empréstimo ou de uma fatura paga. Desfaça o \
             par para alterar."
                .into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
pub mod scene;
