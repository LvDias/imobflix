use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::register::{RegisterBudgetRequest, RegisterBudgetUseCase};
use crate::application::book_access::BookAccess;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryBudgetRepository, InMemoryEntryRepository,
};
use crate::application::repositories::traits::BudgetRepository;
use crate::enterprise::entities::{Book, BookCatalog, Budget, Category, CategoryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, Month};
use crate::test_support::{Catalog, actor, cents, member, owner};

pub struct Scene {
    pub access: BookAccess,
    pub budgets: Arc<InMemoryBudgetRepository>,
    pub catalog: BookCatalog,
    pub expense: Uuid,
    pub removed: Uuid,
    pub ana: Actor,
    without_book: Actor,
    without_finance: Actor,
    stranger: Actor,
}

pub fn december() -> Month {
    Month::new(2025, 12).unwrap()
}

pub fn scene() -> Scene {
    let workspace_id = Uuid::now_v7();
    let books = Arc::new(InMemoryBookRepository::default());
    let members = Arc::new(InMemoryFinanceMembers::default());
    let book = Book::new(workspace_id, "Empresa", BookKind::Business).unwrap();
    books.insert(book.clone());
    let without_book = actor(workspace_id, &["finance:access"]);
    members.set(workspace_id, vec![member(without_book.user_id())]);
    let catalog = Catalog::for_book(workspace_id, book.id());
    let expense = catalog.category(EntryGroup::Expense);
    let mut catalog = catalog.book;
    let data = CategoryData {
        name: "Antiga".into(),
        group: EntryGroup::Expense,
        risk: None,
        external_reference: None,
    };
    let removed = Uuid::now_v7();
    let category = Category::restore(removed, workspace_id, book.id(), data, 2, true);
    catalog.categories.push(category);
    Scene {
        access: BookAccess::new(books, members),
        budgets: Arc::new(InMemoryBudgetRepository::default()),
        catalog,
        expense,
        removed,
        ana: owner(workspace_id),
        without_book,
        without_finance: actor(workspace_id, &["finance:manage"]),
        stranger: owner(Uuid::now_v7()),
    }
}

impl Scene {
    pub fn register_use_case(&self) -> RegisterBudgetUseCase {
        let entries = InMemoryEntryRepository::with([self.catalog.clone()]);
        RegisterBudgetUseCase::new(self.access.clone(), Arc::new(entries), self.budgets.clone())
    }

    pub async fn register(&self, month: Month, amount: i64) -> Result<Budget, UseCaseError> {
        let request = RegisterBudgetRequest {
            book_id: self.catalog.book_id,
            category_id: self.expense,
            month,
            amount: cents(amount),
            external_reference: None,
        };
        let registered = self.register_use_case().handle(&self.ana, request).await;
        registered.map(|response| response.data)
    }

    pub async fn stored(&self) -> Budget {
        let [workspace_id, book_id] = [self.catalog.workspace_id, self.catalog.book_id];
        let budgets = self.budgets.list(workspace_id, book_id).await.unwrap();
        budgets[0].clone()
    }

    pub fn refused(&self) -> [(&Actor, u16); 3] {
        [
            (&self.without_finance, 403),
            (&self.without_book, 404),
            (&self.stranger, 404),
        ]
    }
}
