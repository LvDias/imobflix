use std::sync::Arc;

use shared_kernel::Actor;
use time::Date;
use time::macros::date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{InMemoryBookRepository, InMemoryReserveRepository};
use crate::enterprise::entities::Book;
use crate::enterprise::value_objects::BookKind;
use crate::test_support::{actor, member, owner};

pub const TODAY: Date = date!(2026 - 01 - 15);

pub struct Scene {
    pub access: BookAccess,
    pub reserves: Arc<InMemoryReserveRepository>,
    pub book_id: Uuid,
    pub ana: Actor,
    without_book: Actor,
    without_finance: Actor,
    stranger: Actor,
}

pub fn scene() -> Scene {
    let workspace_id = Uuid::now_v7();
    let books = Arc::new(InMemoryBookRepository::default());
    let members = Arc::new(InMemoryFinanceMembers::default());
    let book = Book::new(workspace_id, "Pessoal", BookKind::Personal).unwrap();
    books.insert(book.clone());
    let without_book = actor(workspace_id, &["finance:access"]);
    members.set(workspace_id, vec![member(without_book.user_id())]);
    Scene {
        access: BookAccess::new(books, members),
        reserves: Arc::new(InMemoryReserveRepository::default()),
        book_id: book.id(),
        ana: owner(workspace_id),
        without_book,
        without_finance: actor(workspace_id, &["finance:manage"]),
        stranger: owner(Uuid::now_v7()),
    }
}

impl Scene {
    pub fn refused(&self) -> [(&Actor, u16); 3] {
        [
            (&self.without_finance, 403),
            (&self.without_book, 404),
            (&self.stranger, 404),
        ]
    }
}
