use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::audit;
use crate::application::book_access::BookAccess;
use crate::application::catalog_data::{CatalogData, active, audit_fields};
use crate::application::repositories::traits::{CatalogRepository, EntryRepository};
use crate::enterprise::entities::BookRecord;

pub struct UpdateRecordRequest<D> {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub today: Date,
    pub data: D,
}

pub struct UpdateRecordResponse<D> {
    pub data: BookRecord<D>,
}

pub struct UpdateRecordUseCase<D> {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    catalog_repository: Arc<dyn CatalogRepository<D>>,
}

impl<D: CatalogData> UpdateRecordUseCase<D> {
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
        request: UpdateRecordRequest<D>,
    ) -> Result<UpdateRecordResponse<D>, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let catalog = self
            .entry_repository
            .catalog(actor.workspace_id(), book.id())
            .await?;
        let before = active::<D>(&catalog, request.id)?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict(D::ENTITY.as_str().into()));
        }
        request.data.check_references(&catalog)?;
        let data = request.data.validated()?;
        if data == *before.data() {
            return Ok(UpdateRecordResponse {
                data: before.clone(),
            });
        }
        let after = BookRecord::restore(
            before.id(),
            before.workspace_id(),
            before.book_id(),
            data,
            before.version() + 1,
            false,
        );
        let event = audit::updated(
            actor,
            D::ENTITY,
            before.id(),
            audit_fields(before),
            audit_fields(&after),
        )?;
        self.catalog_repository
            .update(before, &after, request.today, &event)
            .await?;
        Ok(UpdateRecordResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::{
        InMemoryBookRepository, InMemoryCatalogRepository, InMemoryEntryRepository,
    };
    use crate::enterprise::entities::{Book, CardData};
    use crate::enterprise::value_objects::BookKind;
    use crate::test_support::{Catalog, card, owner};

    #[tokio::test]
    async fn a_card_changes_once_and_a_stale_or_unknown_one_is_refused() {
        let ana = owner(Uuid::now_v7());
        let book = Book::new(ana.workspace_id(), "Empresa", BookKind::Business).unwrap();
        let books = Arc::new(InMemoryBookRepository::default());
        books.insert(book.clone());
        let catalog = Catalog::for_book(ana.workspace_id(), book.id());
        let cards = Arc::new(InMemoryCatalogRepository::<CardData>::default());
        let use_case = UpdateRecordUseCase::new(
            BookAccess::new(books, Arc::new(InMemoryFinanceMembers::default())),
            Arc::new(InMemoryEntryRepository::with([catalog.book.clone()])),
            cards.clone(),
        );
        let save = async |id, version, data| {
            let request = UpdateRecordRequest {
                book_id: book.id(),
                id,
                version,
                today: date!(2026 - 01 - 15),
                data,
            };
            use_case.handle(&ana, request).await
        };

        let same = save(catalog.card, 1, card(" Cartão ", 1_000_000, 25, 5)).await;
        assert_eq!(same.unwrap().data, catalog.book.cards[0]);
        for (id, version, data, status) in [
            (catalog.card, 2, card("Azul", 1, 25, 5), 409),
            (Uuid::now_v7(), 1, card("Azul", 1, 25, 5), 404),
            (catalog.account, 1, card("Azul", 1, 25, 5), 404),
            (catalog.card, 1, card(" ", 1, 25, 5), 422),
        ] {
            let error = save(id, version, data).await.err().unwrap();
            assert_eq!(error.status().as_u16(), status);
        }
        assert_eq!(cards.written().len(), 0);

        let saved = save(catalog.card, 1, card("Azul", 1_000_000, 10, 5)).await;
        let saved = saved.unwrap().data;
        assert_eq!((saved.version(), saved.id()), (2, catalog.card));
        assert_eq!(
            cards.written()[0].1.payload["changes"],
            json!({ "name": { "changed": true }, "closing_day": [25, 10] })
        );
    }
}
