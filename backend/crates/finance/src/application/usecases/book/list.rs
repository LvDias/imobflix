use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_owner;
use crate::application::book_access::{BookAccess, MANAGE_PERMISSION};
use crate::application::ports::{FinanceMember, FinanceMembers};
use crate::application::repositories::traits::{BookAccessRow, BookRepository};
use crate::enterprise::entities::Book;

pub struct ListBooksRequest {
    pub member_id: Option<Uuid>,
}

#[derive(Debug, PartialEq)]
pub struct ListedBook {
    pub book: Book,
    pub member_ids: Option<Vec<Uuid>>,
}

impl ListedBook {
    pub fn for_owner(book: Book, access: &[BookAccessRow], members: &[FinanceMember]) -> Self {
        let opens = |member: &FinanceMember| {
            !member.is_owner
                && access
                    .iter()
                    .any(|row| row.book_id == book.id() && row.member_id == member.id)
        };
        let member_ids = members
            .iter()
            .filter(|member| opens(member))
            .map(|member| member.id)
            .collect();
        Self {
            book,
            member_ids: Some(member_ids),
        }
    }
}

pub struct ListBooksResponse {
    pub data: Vec<ListedBook>,
}

pub struct ListBooksUseCase {
    book_access: BookAccess,
    book_repository: Arc<dyn BookRepository>,
    members: Arc<dyn FinanceMembers>,
}

impl ListBooksUseCase {
    pub fn new(
        book_access: BookAccess,
        book_repository: Arc<dyn BookRepository>,
        members: Arc<dyn FinanceMembers>,
    ) -> Self {
        Self {
            book_access,
            book_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListBooksRequest,
    ) -> Result<ListBooksResponse, UseCaseError> {
        let books = self.book_access.list(actor).await?;
        if request.member_id.is_some() {
            require_owner(actor)?;
        }
        if actor.require(MANAGE_PERMISSION).is_err() {
            let data = books
                .into_iter()
                .map(|book| ListedBook {
                    book,
                    member_ids: None,
                })
                .collect();
            return Ok(ListBooksResponse { data });
        }

        let access = self.book_repository.access(actor.workspace_id()).await?;
        let members = self.members.list(actor.workspace_id()).await?;
        let returns_to = |book: &Book, member_id: Uuid| {
            access
                .iter()
                .any(|row| row.book_id == book.id() && row.member_id == member_id)
        };
        let data = books
            .into_iter()
            .filter(|book| request.member_id.is_none_or(|id| returns_to(book, id)))
            .map(|book| ListedBook::for_owner(book, &access, &members))
            .collect();
        Ok(ListBooksResponse { data })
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
    async fn the_owner_sees_who_opens_each_book_and_what_comes_back_to_who_lost_the_access() {
        let workspace_id = Uuid::now_v7();
        let ana = owner(workspace_id);
        let bia = actor(workspace_id, &[ACCESS_PERMISSION]);
        let person = member(bia.user_id());
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        let company = Book::new(workspace_id, "Empresa", BookKind::Business).unwrap();
        let personal = Book::new(workspace_id, "Pessoal", BookKind::Personal).unwrap();
        books.insert(company.clone());
        books.insert(personal.clone());
        books.grant(company.id(), person.id);
        let use_case = ListBooksUseCase::new(
            BookAccess::new(books.clone(), members.clone()),
            books.clone(),
            members.clone(),
        );
        let list = async |actor: &Actor, member_id| {
            use_case
                .handle(actor, ListBooksRequest { member_id })
                .await
                .map(|response| response.data)
        };
        let listed = |book: &Book, member_ids| ListedBook {
            book: book.clone(),
            member_ids,
        };

        members.set(workspace_id, vec![person.clone()]);
        assert_eq!(
            list(&ana, None).await.unwrap(),
            [
                listed(&company, Some(vec![person.id])),
                listed(&personal, Some(vec![])),
            ]
        );
        assert_eq!(list(&bia, None).await.unwrap(), [listed(&company, None)]);
        let refused = list(&bia, Some(person.id)).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));

        members.set(workspace_id, vec![]);
        assert!(matches!(
            list(&bia, None).await,
            Err(UseCaseError::Forbidden)
        ));
        assert_eq!(
            list(&ana, None).await.unwrap()[0],
            listed(&company, Some(vec![]))
        );
        assert_eq!(
            list(&ana, Some(person.id)).await.unwrap(),
            [listed(&company, Some(vec![]))]
        );
        assert_eq!(list(&ana, Some(Uuid::now_v7())).await.unwrap(), []);
    }
}
