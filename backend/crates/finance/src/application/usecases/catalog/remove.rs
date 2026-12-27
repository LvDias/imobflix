use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit;
use crate::application::book_access::BookAccess;
use crate::application::catalog_data::{CatalogData, active, audit_fields};
use crate::application::repositories::traits::{CatalogRepository, EntryRepository};
use crate::enterprise::entities::BookRecord;

pub struct RemoveRecordRequest {
    pub book_id: Uuid,
    pub id: Uuid,
}

pub struct RemoveRecordResponse<D> {
    pub data: BookRecord<D>,
}

pub struct RemoveRecordUseCase<D> {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    catalog_repository: Arc<dyn CatalogRepository<D>>,
}

impl<D: CatalogData> RemoveRecordUseCase<D> {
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
        request: RemoveRecordRequest,
    ) -> Result<RemoveRecordResponse<D>, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let catalog = self
            .entry_repository
            .catalog(actor.workspace_id(), book.id())
            .await?;
        let record = active::<D>(&catalog, request.id)?;
        let event = audit::deleted(actor, D::ENTITY, record.id(), audit_fields(record))?;
        self.catalog_repository.remove(record, &event).await?;
        Ok(RemoveRecordResponse {
            data: record.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::{
        InMemoryBookRepository, InMemoryCatalogRepository, InMemoryEntryRepository,
    };
    use crate::enterprise::entities::{AccountData, Book};
    use crate::enterprise::value_objects::BookKind;
    use crate::test_support::{Catalog, owner};

    #[tokio::test]
    async fn removes_a_record_of_the_book_and_answers_404_for_any_other() {
        let ana = owner(Uuid::now_v7());
        let book = Book::new(ana.workspace_id(), "Empresa", BookKind::Business).unwrap();
        let books = Arc::new(InMemoryBookRepository::default());
        books.insert(book.clone());
        let catalog = Catalog::for_book(ana.workspace_id(), book.id());
        let accounts = Arc::new(InMemoryCatalogRepository::<AccountData>::default());
        let use_case = RemoveRecordUseCase::new(
            BookAccess::new(books, Arc::new(InMemoryFinanceMembers::default())),
            Arc::new(InMemoryEntryRepository::with([catalog.book.clone()])),
            accounts.clone(),
        );
        let remove = async |id| {
            let request = RemoveRecordRequest {
                book_id: book.id(),
                id,
            };
            use_case.handle(&ana, request).await
        };

        for id in [Uuid::now_v7(), catalog.card] {
            let refused = remove(id).await;
            assert!(matches!(refused, Err(UseCaseError::NotFound("account"))));
        }
        remove(catalog.account).await.unwrap();
        let written = accounts.written();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].0.id(), catalog.account);
        assert_eq!(written[0].1.payload["action"], "deleted");
    }
}
