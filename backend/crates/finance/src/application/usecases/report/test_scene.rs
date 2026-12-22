use std::sync::Arc;

use shared_kernel::Actor;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{InMemoryBookRepository, InMemoryReportRepository};
use crate::enterprise::entities::{Book, MonthTotal, Totals};
use crate::enterprise::value_objects::{BookKind, EntryGroup, Month};
use crate::test_support::{actor, member, owner};

pub struct Scene {
    pub access: BookAccess,
    pub reports: Arc<InMemoryReportRepository>,
    pub book_id: Uuid,
    pub ana: Actor,
    pub without_book: Actor,
    pub without_finance: Actor,
    pub stranger: Actor,
}

pub fn scene() -> Scene {
    let workspace_id = Uuid::now_v7();
    let books = Arc::new(InMemoryBookRepository::default());
    let members = Arc::new(InMemoryFinanceMembers::default());
    let book = Book::new(workspace_id, "Empresa", BookKind::Business).unwrap();
    books.insert(book.clone());
    let without_book = actor(workspace_id, &["finance:access"]);
    members.set(workspace_id, vec![member(without_book.user_id())]);
    Scene {
        access: BookAccess::new(books, members),
        reports: Arc::new(InMemoryReportRepository::default()),
        book_id: book.id(),
        ana: owner(workspace_id),
        without_book,
        without_finance: actor(workspace_id, &["finance:manage"]),
        stranger: owner(Uuid::now_v7()),
    }
}

pub fn total(year: i32, month: u8, group: EntryGroup, counted: i64, settled: i64) -> MonthTotal {
    MonthTotal {
        month: Month::new(year, month).unwrap(),
        category_id: Uuid::now_v7(),
        category_name: format!("Categoria {}", group.as_str()),
        group,
        totals: Totals { counted, settled },
    }
}

macro_rules! assert_refused_without_access {
    ($scene:ident, $use_case:ident, $request:expr) => {
        for (actor, expected) in [
            (&$scene.without_finance, 403),
            (&$scene.without_book, 404),
            (&$scene.stranger, 404),
        ] {
            let refused = $use_case.handle(actor, $request).await.err().unwrap();
            assert_eq!(refused.status(), expected);
        }
    };
}

pub(super) use assert_refused_without_access;
