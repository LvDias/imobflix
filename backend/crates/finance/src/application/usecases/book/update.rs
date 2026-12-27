use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::list::ListedBook;
use super::{audit_fields, require_owner};
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::ports::FinanceMembers;
use crate::application::repositories::traits::{BookChange, BookRepository};

pub struct UpdateBookRequest {
    pub id: Uuid,
    pub version: i32,
    pub name: String,
    pub member_ids: Vec<Uuid>,
}

pub struct UpdateBookResponse {
    pub data: ListedBook,
}

pub struct UpdateBookUseCase {
    book_access: BookAccess,
    book_repository: Arc<dyn BookRepository>,
    members: Arc<dyn FinanceMembers>,
}

impl UpdateBookUseCase {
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
        request: UpdateBookRequest,
    ) -> Result<UpdateBookResponse, UseCaseError> {
        actor.require_change()?;
        require_owner(actor)?;
        let before = self.book_access.open(actor, request.id).await?;
        let after = before.renamed(request.version, &request.name)?;

        let members = self.members.list(actor.workspace_id()).await?;
        let chosen: BTreeSet<Uuid> = request.member_ids.into_iter().collect();
        let can_receive = |id: &Uuid| {
            members
                .iter()
                .any(|member| member.id == *id && !member.is_owner)
        };
        if !chosen.iter().all(can_receive) {
            return Err(UseCaseError::validation(
                "member_ids",
                "Escolha só pessoas com acesso ao financeiro.",
            ));
        }
        let stored: BTreeSet<Uuid> = self
            .book_repository
            .access(actor.workspace_id())
            .await?
            .into_iter()
            .filter(|row| row.book_id == before.id())
            .map(|row| row.member_id)
            .collect();

        let mut events = Vec::new();
        if after != before {
            events.push(audit::updated(
                actor,
                FinanceEntity::Book,
                before.id(),
                audit_fields(&before),
                audit_fields(&after),
            )?);
        }
        if chosen != stored {
            events.push(audit::updated(
                actor,
                FinanceEntity::BookAccess,
                before.id(),
                access_field(&stored),
                access_field(&chosen),
            )?);
        }
        let member_ids: Vec<Uuid> = chosen.into_iter().collect();
        let book = if events.is_empty() {
            before
        } else {
            let change = BookChange {
                before,
                after,
                member_ids: member_ids.clone(),
                events,
            };
            self.book_repository.update(&change).await?
        };
        Ok(UpdateBookResponse {
            data: ListedBook {
                book,
                member_ids: Some(member_ids),
            },
        })
    }
}

fn access_field(member_ids: &BTreeSet<Uuid>) -> Vec<AuditField> {
    let ids: Vec<String> = member_ids.iter().map(ToString::to_string).collect();
    vec![AuditField::shown("member_ids", ids)]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::book_access::ACCESS_PERMISSION;
    use crate::application::ports::{FinanceMember, InMemoryFinanceMembers};
    use crate::application::repositories::fakes::InMemoryBookRepository;
    use crate::enterprise::entities::Book;
    use crate::enterprise::value_objects::BookKind;
    use crate::test_support::{actor, member, owner};

    struct Scene {
        use_case: UpdateBookUseCase,
        access: BookAccess,
        books: Arc<InMemoryBookRepository>,
        members: Arc<InMemoryFinanceMembers>,
        ana: Actor,
        bia: Actor,
        person: FinanceMember,
        book: Book,
    }

    fn scene() -> Scene {
        let ana = owner(Uuid::now_v7());
        let bia = actor(ana.workspace_id(), &[ACCESS_PERMISSION]);
        let person = member(bia.user_id());
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(ana.workspace_id(), vec![person.clone()]);
        let book = Book::new(ana.workspace_id(), "Pessoal", BookKind::Personal).unwrap();
        books.insert(book.clone());
        let access = BookAccess::new(books.clone(), members.clone());
        Scene {
            use_case: UpdateBookUseCase::new(access.clone(), books.clone(), members.clone()),
            access,
            books,
            members,
            ana,
            bia,
            person,
            book,
        }
    }

    impl Scene {
        fn request(&self, version: i32, name: &str, member_ids: &[Uuid]) -> UpdateBookRequest {
            UpdateBookRequest {
                id: self.book.id(),
                version,
                name: name.into(),
                member_ids: member_ids.to_vec(),
            }
        }
    }

    #[tokio::test]
    async fn one_save_renames_and_opens_the_book_and_a_repetition_records_nothing() {
        let scene = scene();
        let request = scene.request(1, "Casa", &[scene.person.id, scene.person.id]);
        let saved = scene
            .use_case
            .handle(&scene.ana, request)
            .await
            .unwrap()
            .data;
        assert_eq!((saved.book.name(), saved.book.version()), ("Casa", 2));
        assert_eq!(saved.member_ids, Some(vec![scene.person.id]));
        assert!(scene.access.open(&scene.bia, scene.book.id()).await.is_ok());

        let request = scene.request(2, "Casa", &[scene.person.id]);
        let saved = scene
            .use_case
            .handle(&scene.ana, request)
            .await
            .unwrap()
            .data;
        assert_eq!(saved.book.version(), 2);
        let changes: Vec<_> = scene
            .books
            .events()
            .into_iter()
            .map(|event| {
                (
                    event.payload["entity"].clone(),
                    event.payload["changes"].clone(),
                )
            })
            .collect();
        let none: [&str; 0] = [];
        assert_eq!(
            changes,
            [
                (
                    json!("finance.book"),
                    json!({ "name": { "changed": true } })
                ),
                (
                    json!("finance.book_access"),
                    json!({ "member_ids": [none, [scene.person.id.to_string()]] })
                ),
            ]
        );
    }

    #[tokio::test]
    async fn finance_access_given_back_returns_the_book_unless_the_owner_saved_it_meanwhile() {
        let scene = scene();
        let workspace_id = scene.ana.workspace_id();
        scene.books.grant(scene.book.id(), scene.person.id);
        scene.members.set(workspace_id, vec![]);
        let refused = scene.access.open(&scene.bia, scene.book.id()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        scene.members.set(workspace_id, vec![scene.person.clone()]);
        assert!(scene.access.open(&scene.bia, scene.book.id()).await.is_ok());

        scene.members.set(workspace_id, vec![]);
        let request = scene.request(1, "Pessoal", &[]);
        scene.use_case.handle(&scene.ana, request).await.unwrap();
        scene.members.set(workspace_id, vec![scene.person.clone()]);
        let refused = scene.access.open(&scene.bia, scene.book.id()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));
    }

    #[tokio::test]
    async fn refusals_change_nothing() {
        let scene = scene();
        let mut titular = member(scene.ana.user_id());
        titular.is_owner = true;
        let members = vec![scene.person.clone(), titular.clone()];
        scene.members.set(scene.ana.workspace_id(), members);
        scene.books.grant(scene.book.id(), scene.person.id);
        let stranger = owner(Uuid::now_v7());
        for (actor, request, status, field) in [
            (&scene.bia, scene.request(1, "Casa", &[]), 403, None),
            (&stranger, scene.request(1, "Casa", &[]), 404, None),
            (&scene.ana, scene.request(2, "Casa", &[]), 409, None),
            (&scene.ana, scene.request(1, "", &[]), 422, Some("name")),
            (
                &scene.ana,
                scene.request(1, "Casa", &[Uuid::now_v7()]),
                422,
                Some("member_ids"),
            ),
            (
                &scene.ana,
                scene.request(1, "Casa", &[titular.id]),
                422,
                Some("member_ids"),
            ),
        ] {
            let error = scene.use_case.handle(actor, request).await.err().unwrap();
            assert_eq!(error.status().as_u16(), status);
            assert_eq!(error.body().error.field.as_deref(), field);
        }
        assert!(scene.books.events().is_empty());
    }
}
