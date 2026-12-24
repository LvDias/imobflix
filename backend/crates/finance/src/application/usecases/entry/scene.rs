use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::register::{RegisterEntryRequest, RegisterEntryUseCase};
use super::{EntryDesk, EntryDetails, EntryFields};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryEntryRepository, InMemoryInvoiceRepository,
};
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{Book, Entry, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryOrigin, EntryStatus};
use crate::test_support::{Catalog, actor, member, owner};

pub struct Scene {
    pub desk: EntryDesk,
    pub entries: Arc<InMemoryEntryRepository>,
    pub invoices: Arc<InMemoryInvoiceRepository>,
    pub company: Catalog,
    pub personal: Catalog,
    pub owner: Actor,
    pub company_member: Actor,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let [company, personal] = [
            ("Empresa", BookKind::Business),
            ("Pessoal", BookKind::Personal),
        ]
        .map(|(name, kind)| {
            let book = Book::new(workspace_id, name, kind).unwrap();
            books.insert(book.clone());
            Catalog::for_book(workspace_id, book.id())
        });
        let company_member = actor(workspace_id, &[ACCESS_PERMISSION]);
        let person = member(company_member.user_id());
        books.grant(company.book.book_id, person.id);
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![person]);
        let entries = Arc::new(InMemoryEntryRepository::with([
            company.book.clone(),
            personal.book.clone(),
        ]));
        let invoices = Arc::new(InMemoryInvoiceRepository::over(entries.clone()));
        Self {
            desk: EntryDesk::new(
                BookAccess::new(books, members),
                entries.clone(),
                entries.clone(),
                invoices.clone(),
            ),
            entries,
            invoices,
            company,
            personal,
            owner,
            company_member,
        }
    }

    pub fn book_id(&self) -> Uuid {
        self.company.book.book_id
    }

    pub fn request(&self, data: EntryData, installments: Option<u16>) -> RegisterEntryRequest {
        RegisterEntryRequest {
            book_id: self.book_id(),
            action_id: Uuid::now_v7(),
            external_reference: data.external_reference.clone(),
            fields: fields(data),
            installments,
        }
    }

    pub async fn register(
        &self,
        data: EntryData,
        installments: Option<u16>,
    ) -> Result<Vec<EntryDetails>, UseCaseError> {
        RegisterEntryUseCase::new(self.desk.clone())
            .handle(&self.owner, self.request(data, installments))
            .await
            .map(|response| response.data)
    }

    pub async fn store(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.owner).create([entry.clone()]);
        self.entries.save(&batch).await.unwrap();
        entry
    }

    pub async fn transfer(&self) -> Entry {
        let transfer_id = Some(Uuid::now_v7());
        let side = |catalog: &Catalog, group| EntryData {
            description: "Retirada para Pessoal".into(),
            note: Some("Combinado com Pessoal".into()),
            external_reference: Some("linha 7".into()),
            origin: EntryOrigin::Transfer,
            transfer_id,
            ..catalog.entry(group)
        };
        let received = side(&self.personal, EntryGroup::Income);
        self.store(&self.personal, received).await;
        let sent = side(&self.company, EntryGroup::Withdrawal);
        self.store(&self.company, sent).await
    }

    pub async fn linked(&self) -> Vec<Entry> {
        let expense = self.company.entry(EntryGroup::Expense);
        let mut entries = vec![self.transfer().await];
        for data in [
            EntryData {
                origin: EntryOrigin::Charge(Uuid::now_v7()),
                ..expense.clone()
            },
            EntryData {
                origin: EntryOrigin::Loan(Uuid::now_v7()),
                ..expense
            },
            EntryData {
                status: EntryStatus::Settled,
                invoice_payment_id: Some(Uuid::now_v7()),
                ..self.company.card_entry()
            },
        ] {
            entries.push(self.store(&self.company, data).await);
        }
        entries
    }

    pub fn stored(&self, id: Uuid) -> Option<Entry> {
        let mut entries = self.entries.entries().into_iter();
        entries.find(|entry| entry.id() == id)
    }
}

pub fn fields(data: EntryData) -> EntryFields {
    EntryFields {
        date: data.date,
        description: data.description,
        category_id: data.category_id,
        subcategory_id: data.subcategory_id,
        payment_method: data.payment_method,
        account_id: data.account_id,
        card_id: data.card_id,
        amount: data.amount,
        status: data.status,
        frequency: data.frequency,
        note: data.note,
    }
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().and_then(|error| error.body().error.field)
}
