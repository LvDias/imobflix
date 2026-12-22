use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::{BookRepository, EntryRepository};
use crate::enterprise::entities::{BookCatalog, BookRecord};

pub struct GetCatalogRequest {
    pub book_id: Uuid,
}

pub struct GetCatalogResponse {
    pub data: BookCatalog,
    pub ids_with_entries: Vec<Uuid>,
}

pub struct GetCatalogUseCase {
    book_access: BookAccess,
    book_repository: Arc<dyn BookRepository>,
    entry_repository: Arc<dyn EntryRepository>,
}

impl GetCatalogUseCase {
    pub fn new(
        book_access: BookAccess,
        book_repository: Arc<dyn BookRepository>,
        entry_repository: Arc<dyn EntryRepository>,
    ) -> Self {
        Self {
            book_access,
            book_repository,
            entry_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCatalogRequest,
    ) -> Result<GetCatalogResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let mut catalog = self
            .entry_repository
            .catalog(workspace_id, book.id())
            .await?;
        catalog.categories.retain(|record| !record.is_removed());
        catalog.accounts.retain(|record| !record.is_removed());
        catalog.cards.retain(|record| !record.is_removed());
        let active: Vec<Uuid> = catalog.categories.iter().map(BookRecord::id).collect();
        catalog.subcategories.retain(|record| {
            let owner = record.data().category_id;
            !record.is_removed() && owner.is_none_or(|id| active.contains(&id))
        });
        Ok(GetCatalogResponse {
            data: catalog,
            ids_with_entries: self
                .book_repository
                .ids_with_entries(workspace_id, book.id())
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::{
        InMemoryBookRepository, InMemoryEntryRepository,
    };
    use crate::enterprise::entities::{Book, Category, Subcategory, SubcategoryData};
    use crate::enterprise::value_objects::BookKind;
    use crate::test_support::{Catalog, owner};

    #[tokio::test]
    async fn removed_records_and_the_subcategories_of_a_removed_category_leave_the_choices() {
        let ana = owner(Uuid::now_v7());
        let book = Book::new(ana.workspace_id(), "Empresa", BookKind::Business).unwrap();
        let books = Arc::new(InMemoryBookRepository::default());
        books.insert(book.clone());
        let mut catalog = Catalog::for_book(ana.workspace_id(), book.id()).book;
        let gone = catalog.categories.remove(0);
        catalog.categories.push(Category::restore(
            gone.id(),
            gone.workspace_id(),
            gone.book_id(),
            gone.data().clone(),
            2,
            true,
        ));
        let kept = catalog.categories[0].id();
        let general = catalog.subcategories[0].id();
        let mut expected = vec![general];
        for category_id in [gone.id(), kept] {
            let data = SubcategoryData {
                category_id: Some(category_id),
                name: "Detalhe".into(),
            };
            let subcategory = Subcategory::new(ana.workspace_id(), book.id(), data).unwrap();
            if category_id == kept {
                expected.push(subcategory.id());
            }
            catalog.subcategories.push(subcategory);
        }
        books.set_ids_with_entries(vec![kept]);
        let use_case = GetCatalogUseCase::new(
            BookAccess::new(books.clone(), Arc::new(InMemoryFinanceMembers::default())),
            books,
            Arc::new(InMemoryEntryRepository::with([catalog])),
        );

        let request = || GetCatalogRequest { book_id: book.id() };
        let response = use_case.handle(&ana, request()).await.unwrap();
        assert_eq!(response.data.categories.len(), 5);
        assert!(response.data.category(gone.id()).is_none());
        let subcategories: Vec<Uuid> = response
            .data
            .subcategories
            .iter()
            .map(BookRecord::id)
            .collect();
        assert_eq!(subcategories, expected);
        assert_eq!(response.ids_with_entries, [kept]);
        let refused = use_case.handle(&owner(Uuid::now_v7()), request()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));
    }
}
