use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{audit_fields, require_owner};
use crate::application::audit::{self, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::BookRepository;
use crate::enterprise::entities::Book;

pub struct RemoveBookRequest {
    pub id: Uuid,
}

pub struct RemoveBookResponse {
    pub data: Book,
}

pub struct RemoveBookUseCase {
    book_access: BookAccess,
    book_repository: Arc<dyn BookRepository>,
}

impl RemoveBookUseCase {
    pub fn new(book_access: BookAccess, book_repository: Arc<dyn BookRepository>) -> Self {
        Self {
            book_access,
            book_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveBookRequest,
    ) -> Result<RemoveBookResponse, UseCaseError> {
        actor.require_change()?;
        require_owner(actor)?;
        let book = self.book_access.open(actor, request.id).await?;
        let event = audit::deleted(actor, FinanceEntity::Book, book.id(), audit_fields(&book))?;
        self.book_repository.remove(&book, &event).await?;
        Ok(RemoveBookResponse { data: book })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::book_access::ACCESS_PERMISSION;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::InMemoryBookRepository;
    use crate::enterprise::value_objects::BookKind;
    use crate::test_support::{actor, member, owner};

    #[tokio::test]
    async fn only_the_owner_removes_and_only_once() {
        let ana = owner(Uuid::now_v7());
        let bia = actor(ana.workspace_id(), &[ACCESS_PERMISSION]);
        let person = member(bia.user_id());
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(ana.workspace_id(), vec![person.clone()]);
        let book = Book::new(ana.workspace_id(), "Empresa", BookKind::Business).unwrap();
        books.insert(book.clone());
        books.grant(book.id(), person.id);
        let access = BookAccess::new(books.clone(), members);
        let use_case = RemoveBookUseCase::new(access, books.clone());
        let remove = async |actor: &Actor| {
            use_case
                .handle(actor, RemoveBookRequest { id: book.id() })
                .await
                .map(|response| response.data)
        };

        assert!(matches!(remove(&bia).await, Err(UseCaseError::Forbidden)));
        assert!(matches!(
            remove(&owner(Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("book"))
        ));
        assert_eq!(remove(&ana).await.unwrap(), book);
        assert!(matches!(
            remove(&ana).await,
            Err(UseCaseError::NotFound("book"))
        ));
        let events = books.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["action"], "deleted");
    }
}
