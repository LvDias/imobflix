use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use time::macros::date;
use uuid::Uuid;

use super::get::{GetInvoiceRequest, GetInvoiceUseCase, InvoiceDetails};
use super::get_entry_invoice::{GetEntryInvoiceRequest, GetEntryInvoiceUseCase};
use super::move_entry::{MoveEntryRequest, MoveEntryUseCase};
use super::pay::{PayInvoiceRequest, PayInvoiceUseCase};
use super::undo::{UndoPaymentRequest, UndoPaymentUseCase};
use super::{EntryInvoice, InvoiceDesk, PaymentDetails};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryEntryRepository, InMemoryInvoiceRepository,
};
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{
    BillingDays, Book, BookRecord, CardData, Entry, EntryData, PreviousBillingDays,
};
use crate::enterprise::value_objects::{BookKind, EntryGroup};
use crate::test_support::{Catalog, actor, cents, member, owner};

pub const TODAY: Date = date!(2026 - 01 - 15);

pub struct Scene {
    pub desk: InvoiceDesk,
    pub entries: Arc<InMemoryEntryRepository>,
    pub invoices: Arc<InMemoryInvoiceRepository>,
    pub catalog: Catalog,
    pub other: Catalog,
    pub owner: Actor,
    pub member: Actor,
    pub outsider: Actor,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let [catalog, other] = [BookKind::Personal, BookKind::Business].map(|kind| {
            let book = Book::new(workspace_id, "Livro", kind).unwrap();
            books.insert(book.clone());
            Catalog::for_book(workspace_id, book.id())
        });
        let [guest, outsider] = [(), ()].map(|()| actor(workspace_id, &[ACCESS_PERMISSION]));
        let people = [&guest, &outsider].map(|person| member(person.user_id()));
        books.grant(catalog.book.book_id, people[0].id);
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, people.into());
        let entries = Arc::new(InMemoryEntryRepository::with([
            catalog.book.clone(),
            other.book.clone(),
        ]));
        let invoices = Arc::new(InMemoryInvoiceRepository::over(entries.clone()));
        Self {
            desk: InvoiceDesk::new(
                BookAccess::new(books, members),
                entries.clone(),
                entries.clone(),
                invoices.clone(),
            ),
            entries,
            invoices,
            catalog,
            other,
            owner,
            member: guest,
            outsider,
        }
    }

    pub fn book_id(&self) -> Uuid {
        self.catalog.book.book_id
    }

    pub async fn store(&self, data: EntryData) -> Entry {
        self.store_in(&self.catalog, data).await
    }

    async fn store_in(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.owner).create([entry.clone()]);
        self.entries.save(&batch).await.unwrap();
        entry
    }

    pub async fn buy(&self, date: Date, amount: i64) -> Entry {
        self.store(EntryData {
            date,
            amount: cents(amount),
            ..self.catalog.card_entry()
        })
        .await
    }

    pub async fn paired_purchase(&self) -> Entry {
        let transfer_id = Some(Uuid::now_v7());
        let received = EntryData {
            transfer_id,
            ..self.other.entry(EntryGroup::Contribution)
        };
        self.store_in(&self.other, received).await;
        self.store(EntryData {
            date: date!(2025 - 12 - 12),
            note: Some("Combinado com a empresa".into()),
            transfer_id,
            ..self.catalog.card_entry()
        })
        .await
    }

    pub async fn change(&self, entry: &Entry, data: EntryData) {
        let after = entry
            .changed(&self.catalog.book, entry.version(), data)
            .unwrap();
        let batch = EntryBatch::new(&self.owner).update(entry.clone(), after);
        self.entries.save(&batch).await.unwrap();
    }

    pub fn stored(&self, id: Uuid) -> Entry {
        let mut entries = self.entries.entries().into_iter();
        entries.find(|entry| entry.id() == id).unwrap()
    }

    pub fn change_card(&self, data: CardData, old_days_until: Option<Date>) {
        self.replace_card(data, false);
        if let Some(valid_until) = old_days_until {
            let old = self.catalog.book.cards[0].data();
            let days = BillingDays {
                closing: old.closing_day,
                due: old.due_day,
            };
            let previous = PreviousBillingDays { valid_until, days };
            self.invoices
                .set_previous_days(vec![(self.catalog.card, previous)]);
        }
    }

    pub fn remove_card(&self) {
        self.replace_card(self.catalog.book.cards[0].data().clone(), true);
    }

    fn replace_card(&self, data: CardData, removed: bool) {
        let mut book = self.catalog.book.clone();
        book.cards = vec![BookRecord::restore(
            self.catalog.card,
            book.workspace_id,
            book.book_id,
            data,
            2,
            removed,
        )];
        self.entries.set_catalog(book);
    }

    pub async fn invoice(&self, closing_on: Date) -> Result<InvoiceDetails, UseCaseError> {
        self.invoice_seen_by(&self.owner, closing_on).await
    }

    pub async fn invoice_seen_by(
        &self,
        actor: &Actor,
        closing_on: Date,
    ) -> Result<InvoiceDetails, UseCaseError> {
        let request = GetInvoiceRequest {
            book_id: self.book_id(),
            card_id: self.catalog.card,
            closing_on,
            today: TODAY,
        };
        let use_case = GetInvoiceUseCase::new(self.desk.clone());
        Ok(use_case.handle(actor, request).await?.data)
    }

    pub fn payment(&self, closing_on: Date, total: i64) -> PayInvoiceRequest {
        PayInvoiceRequest {
            book_id: self.book_id(),
            card_id: self.catalog.card,
            closing_on,
            action_id: Uuid::now_v7(),
            total,
            account_id: self.catalog.account,
            date: TODAY,
            today: TODAY,
        }
    }

    pub async fn pay(&self, closing_on: Date, total: i64) -> Result<PaymentDetails, UseCaseError> {
        let use_case = PayInvoiceUseCase::new(self.desk.clone());
        let request = self.payment(closing_on, total);
        Ok(use_case.handle(&self.owner, request).await?.data)
    }

    pub async fn undo(&self, payment_id: Uuid) -> Result<PaymentDetails, UseCaseError> {
        self.undo_as(&self.owner, payment_id).await
    }

    pub async fn undo_as(
        &self,
        actor: &Actor,
        payment_id: Uuid,
    ) -> Result<PaymentDetails, UseCaseError> {
        let request = UndoPaymentRequest {
            book_id: self.book_id(),
            card_id: self.catalog.card,
            payment_id,
        };
        let use_case = UndoPaymentUseCase::new(self.desk.clone());
        Ok(use_case.handle(actor, request).await?.data)
    }

    pub async fn entry_invoice(
        &self,
        actor: &Actor,
        entry_id: Uuid,
    ) -> Result<EntryInvoice, UseCaseError> {
        let request = GetEntryInvoiceRequest {
            book_id: self.book_id(),
            entry_id,
        };
        let use_case = GetEntryInvoiceUseCase::new(self.desk.clone());
        Ok(use_case.handle(actor, request).await?.data)
    }

    pub async fn move_entry(
        &self,
        entry_id: Uuid,
        closing_on: Date,
    ) -> Result<EntryInvoice, UseCaseError> {
        self.move_as(&self.owner, entry_id, closing_on).await
    }

    pub async fn move_as(
        &self,
        actor: &Actor,
        entry_id: Uuid,
        closing_on: Date,
    ) -> Result<EntryInvoice, UseCaseError> {
        let request = MoveEntryRequest {
            book_id: self.book_id(),
            entry_id,
            closing_on,
        };
        let use_case = MoveEntryUseCase::new(self.desk.clone());
        Ok(use_case.handle(actor, request).await?.data)
    }
}

pub fn closings(found: &EntryInvoice) -> (Option<Date>, Date, Option<Date>) {
    (
        found.previous.map(|period| period.closing_on),
        found.current.closing_on,
        found.next.map(|period| period.closing_on),
    )
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().and_then(|error| error.body().error.field)
}

pub fn message<T>(result: Result<T, UseCaseError>) -> (u16, String) {
    let error = result.err().unwrap();
    (error.status().as_u16(), error.body().error.message)
}
