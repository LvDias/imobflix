use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::macros::date;
use uuid::Uuid;

use super::register::{RegisterTransferRequest, RegisterTransferUseCase};
use super::register_personal_money::{RegisterPersonalMoneyRequest, RegisterPersonalMoneyUseCase};
use super::{EntryToPair, NewSide, SideFields, TransferDesk, TransferDetails};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryEntryRepository, InMemoryTransferRepository,
};
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{Book, Entry, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus};
use crate::test_support::{Catalog, actor, cents, member, owner};

pub struct Scene {
    pub desk: TransferDesk,
    pub access: BookAccess,
    pub entries: Arc<InMemoryEntryRepository>,
    pub transfers: Arc<InMemoryTransferRepository>,
    pub company: Catalog,
    pub personal: Catalog,
    pub hidden: Catalog,
    pub owner: Actor,
    pub company_member: Actor,
    pub both_member: Actor,
    pub outsider: Actor,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let [company, personal, hidden] = [
            ("Empresa", BookKind::Business),
            ("Pessoal", BookKind::Personal),
            ("Reservado", BookKind::Personal),
        ]
        .map(|(name, kind)| {
            let book = Book::new(workspace_id, name, kind).unwrap();
            books.insert(book.clone());
            Catalog::for_book(workspace_id, book.id())
        });
        let [company_member, both_member, outsider] =
            [(); 3].map(|()| actor(workspace_id, &[ACCESS_PERMISSION]));
        let people =
            [&company_member, &both_member, &outsider].map(|person| member(person.user_id()));
        books.grant(company.book.book_id, people[0].id);
        books.grant(company.book.book_id, people[1].id);
        books.grant(personal.book.book_id, people[1].id);
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, people.to_vec());
        let entries = Arc::new(InMemoryEntryRepository::with(
            [&company, &personal, &hidden].map(|catalog| catalog.book.clone()),
        ));
        let transfers = Arc::new(InMemoryTransferRepository::new(entries.clone()));
        let access = BookAccess::new(books, members);
        Self {
            desk: TransferDesk::new(access.clone(), entries.clone(), transfers.clone()),
            access,
            entries,
            transfers,
            company,
            personal,
            hidden,
            owner,
            company_member,
            both_member,
            outsider,
        }
    }

    pub fn request(&self, sender: NewSide, receiver: NewSide) -> RegisterTransferRequest {
        RegisterTransferRequest {
            action_id: Uuid::now_v7(),
            date: date!(2026 - 01 - 10),
            amount: cents(350_000),
            status: EntryStatus::Settled,
            description: "Retirada para Pessoal".into(),
            sender,
            receiver,
        }
    }

    pub async fn register(
        &self,
        sender: NewSide,
        receiver: NewSide,
    ) -> Result<TransferDetails, UseCaseError> {
        RegisterTransferUseCase::new(self.desk.clone())
            .handle(&self.owner, self.request(sender, receiver))
            .await
            .map(|response| response.data)
    }

    pub async fn transfer(&self) -> TransferDetails {
        let sender = side(&self.company, EntryGroup::Withdrawal);
        let receiver = side(&self.personal, EntryGroup::Income);
        self.register(sender, receiver).await.unwrap()
    }

    pub fn personal_money_request(&self, sender: Option<NewSide>) -> RegisterPersonalMoneyRequest {
        RegisterPersonalMoneyRequest {
            action_id: Uuid::now_v7(),
            book_id: self.company.book.book_id,
            date: date!(2026 - 01 - 11),
            amount: cents(18_745),
            status: EntryStatus::Settled,
            description: "Combustível de visitas".into(),
            note: Some("Três visitas".into()),
            expense: side(&self.company, EntryGroup::Expense).fields,
            receiver: side(&self.company, EntryGroup::Contribution).fields,
            sender,
        }
    }

    pub async fn personal_money(&self, sender: Option<NewSide>) -> TransferDetails {
        RegisterPersonalMoneyUseCase::new(self.desk.clone())
            .handle(&self.owner, self.personal_money_request(sender))
            .await
            .unwrap()
            .data
    }

    pub async fn store(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.owner).create([entry.clone()]);
        self.entries.save(&batch).await.unwrap();
        entry
    }

    pub fn stored(&self, id: Uuid) -> Option<Entry> {
        let mut entries = self.entries.entries().into_iter();
        entries.find(|entry| entry.id() == id)
    }
}

pub fn side(catalog: &Catalog, group: EntryGroup) -> NewSide {
    NewSide {
        book_id: catalog.book.book_id,
        fields: SideFields {
            category_id: catalog.category(group),
            subcategory_id: None,
            account_id: None,
        },
    }
}

pub fn chosen(entry: &Entry) -> EntryToPair {
    EntryToPair {
        book_id: entry.book_id(),
        id: entry.id(),
        version: entry.version(),
    }
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().and_then(|error| error.body().error.field)
}

pub fn code<T>(result: Result<T, UseCaseError>) -> Option<&'static str> {
    result.err().map(|error| error.body().error.code)
}
