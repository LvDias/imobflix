use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit;
use crate::application::book_access::BookAccess;
use crate::application::catalog_data::{CatalogData, audit_fields};
use crate::application::repositories::traits::{CatalogRepository, EntryRepository};
use crate::enterprise::entities::BookRecord;

pub struct RegisterRecordRequest<D> {
    pub book_id: Uuid,
    pub data: D,
}

pub struct RegisterRecordResponse<D> {
    pub data: BookRecord<D>,
}

pub struct RegisterRecordUseCase<D> {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    catalog_repository: Arc<dyn CatalogRepository<D>>,
}

impl<D: CatalogData> RegisterRecordUseCase<D> {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        catalog_repository: Arc<dyn CatalogRepository<D>>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            catalog_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterRecordRequest<D>,
    ) -> Result<RegisterRecordResponse<D>, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let catalog = self
            .entry_repository
            .catalog(workspace_id, book.id())
            .await?;
        request.data.check_references(&catalog)?;
        let record = BookRecord::new(workspace_id, book.id(), request.data)?;
        let event = audit::created(actor, D::ENTITY, record.id(), audit_fields(&record))?;
        self.catalog_repository.create(&record, &event).await?;
        Ok(RegisterRecordResponse { data: record })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::{
        InMemoryBookRepository, InMemoryCatalogRepository, InMemoryEntryRepository,
    };
    use crate::enterprise::entities::{AccountData, Book, SubcategoryData};
    use crate::enterprise::value_objects::{BookKind, EntryGroup, LastDigits};
    use crate::test_support::{Catalog, owner};

    struct Scene {
        ana: Actor,
        book: Book,
        catalog: Catalog,
        access: BookAccess,
        entries: Arc<InMemoryEntryRepository>,
    }

    fn scene() -> Scene {
        let ana = owner(Uuid::now_v7());
        let book = Book::new(ana.workspace_id(), "Empresa", BookKind::Business).unwrap();
        let books = Arc::new(InMemoryBookRepository::default());
        books.insert(book.clone());
        let catalog = Catalog::for_book(ana.workspace_id(), book.id());
        Scene {
            access: BookAccess::new(books, Arc::new(InMemoryFinanceMembers::default())),
            entries: Arc::new(InMemoryEntryRepository::with([catalog.book.clone()])),
            ana,
            book,
            catalog,
        }
    }

    #[tokio::test]
    async fn the_audit_of_an_account_never_shows_the_bank_or_the_digits() {
        let scene = scene();
        let accounts = Arc::new(InMemoryCatalogRepository::default());
        let use_case = RegisterRecordUseCase::new(scene.access, scene.entries, accounts.clone());
        let request = |book_id| RegisterRecordRequest {
            book_id,
            data: AccountData {
                name: " Reserva ".into(),
                bank: Some("Banco Inventado".into()),
                last_digits: Some(LastDigits::parse("0042").unwrap()),
            },
        };
        let missing = use_case.handle(&scene.ana, request(Uuid::now_v7())).await;
        assert!(matches!(missing, Err(UseCaseError::NotFound("book"))));
        let account = use_case
            .handle(&scene.ana, request(scene.book.id()))
            .await
            .unwrap()
            .data;

        assert_eq!(account.data().name, "Reserva");
        let written = accounts.written();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].0, account);
        assert_eq!(written[0].1.payload["entity"], "finance.account");
        assert_eq!(
            written[0].1.payload["changes"],
            json!({
                "book_id": scene.book.id().to_string(),
                "name": "Reserva",
                "bank": { "changed": true },
                "last_digits": { "changed": true }
            })
        );
    }

    #[tokio::test]
    async fn a_subcategory_belongs_to_a_category_of_the_book_or_to_all() {
        let scene = scene();
        let subcategories = Arc::new(InMemoryCatalogRepository::default());
        let use_case =
            RegisterRecordUseCase::new(scene.access, scene.entries, subcategories.clone());
        let own = scene.catalog.category(EntryGroup::Expense);
        let foreign = Catalog::new().category(EntryGroup::Expense);
        for (category_id, accepted) in [(None, true), (Some(own), true), (Some(foreign), false)] {
            let request = RegisterRecordRequest {
                book_id: scene.book.id(),
                data: SubcategoryData {
                    category_id,
                    name: "Detalhe".into(),
                },
            };
            let result = use_case.handle(&scene.ana, request).await;
            assert_eq!(result.is_ok(), accepted);
            if let Err(error) = result {
                assert_eq!(error.body().error.field.as_deref(), Some("category"));
            }
        }
        assert_eq!(subcategories.written().len(), 2);
    }
}
