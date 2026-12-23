use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::PositionDesk;
use super::register::{RegisterPositionRequest, RegisterPositionUseCase};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::position_data::PositionData;
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryEntryRepository, InMemoryPositionRepository,
};
use crate::enterprise::entities::{Book, BookRecord};
use crate::enterprise::value_objects::BookKind;
use crate::test_support::{Catalog, actor, member, owner};

pub struct Scene {
    pub owner: Actor,
    pub outsider: Actor,
    pub access: BookAccess,
    pub entries: Arc<InMemoryEntryRepository>,
    pub company: Catalog,
    pub personal: Catalog,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        let [company, personal] = [BookKind::Business, BookKind::Personal].map(|kind| {
            let book = Book::new(workspace_id, "Livro inventado", kind).unwrap();
            books.insert(book.clone());
            Catalog::for_book(workspace_id, book.id())
        });
        let outsider = actor(workspace_id, &[ACCESS_PERMISSION]);
        let person = member(outsider.user_id());
        books.grant(personal.book.book_id, person.id);
        members.set(workspace_id, vec![person]);
        Self {
            owner,
            outsider,
            access: BookAccess::new(books, members),
            entries: Arc::new(InMemoryEntryRepository::with([
                company.book.clone(),
                personal.book.clone(),
            ])),
            company,
            personal,
        }
    }

    pub fn book_id(&self) -> Uuid {
        self.company.book.book_id
    }

    pub fn desk<D: PositionData>(
        &self,
        positions: Arc<InMemoryPositionRepository<D>>,
    ) -> PositionDesk<D> {
        PositionDesk {
            book_access: self.access.clone(),
            entry_repository: self.entries.clone(),
            position_repository: positions,
        }
    }

    pub async fn register<D: PositionData>(
        &self,
        desk: &PositionDesk<D>,
        data: D,
    ) -> Result<BookRecord<D>, UseCaseError> {
        let request = RegisterPositionRequest {
            book_id: self.book_id(),
            action_id: Uuid::now_v7(),
            data,
        };
        let use_case = RegisterPositionUseCase::new(desk.clone());
        Ok(use_case.handle(&self.owner, request).await?.data.record)
    }
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.err().unwrap().status().as_u16()
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().unwrap().body().error.field
}
