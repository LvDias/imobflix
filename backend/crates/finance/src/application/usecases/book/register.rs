use std::sync::Arc;

use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use uuid::Uuid;

use super::list::ListedBook;
use super::{audit_fields, require_owner};
use crate::application::action::Action;
use crate::application::audit::{self, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::catalog_data::{self, CatalogData};
use crate::application::ports::FinanceMembers;
use crate::application::repositories::traits::{BookRepository, NewBook};
use crate::enterprise::entities::{
    Book, BookRecord, Category, CategoryData, Subcategory, SubcategoryData,
};
use crate::enterprise::value_objects::{BookKind, starting_categories};

pub struct RegisterBookRequest {
    pub action_id: Uuid,
    pub name: String,
    pub kind: BookKind,
    pub left_out_categories: Vec<String>,
}

pub struct RegisterBookResponse {
    pub data: ListedBook,
}

pub struct RegisterBookUseCase {
    book_access: BookAccess,
    book_repository: Arc<dyn BookRepository>,
    members: Arc<dyn FinanceMembers>,
}

impl RegisterBookUseCase {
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
        request: RegisterBookRequest,
    ) -> Result<RegisterBookResponse, UseCaseError> {
        actor.require_change()?;
        require_owner(actor)?;
        let action = Action::new(actor, "book.register", request.action_id);
        let new = new_book(actor, &request)?;
        let id = self.book_repository.create(&new, &action).await?;
        let book = self.book_access.open(actor, id).await?;
        let access = self.book_repository.access(actor.workspace_id()).await?;
        let members = self.members.list(actor.workspace_id()).await?;
        Ok(RegisterBookResponse {
            data: ListedBook::for_owner(book, &access, &members),
        })
    }
}

fn new_book(actor: &Actor, request: &RegisterBookRequest) -> Result<NewBook, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let book = Book::new(workspace_id, &request.name, request.kind)?;
    let mut starting = starting_categories(request.kind);
    let left_out = &request.left_out_categories;
    if left_out
        .iter()
        .any(|name| !starting.iter().any(|category| category.name == name))
    {
        return Err(UseCaseError::validation(
            "left_out_categories",
            "Escolha entre as categorias sugeridas.",
        ));
    }
    starting.retain(|category| !left_out.iter().any(|name| name == category.name));

    let mut categories = Vec::new();
    let mut subcategories = Vec::new();
    for category in starting {
        let data = CategoryData {
            name: category.name.into(),
            group: category.group,
            risk: category.risk,
            external_reference: None,
        };
        let created = Category::new(workspace_id, book.id(), data)?;
        if let Some(name) = category.subcategory {
            let data = SubcategoryData {
                category_id: Some(created.id()),
                name: name.into(),
            };
            subcategories.push(Subcategory::new(workspace_id, book.id(), data)?);
        }
        categories.push(created);
    }

    let entity = FinanceEntity::Book;
    let mut events = vec![audit::created(
        actor,
        entity,
        book.id(),
        audit_fields(&book),
    )?];
    events.extend(created_events(actor, &categories)?);
    events.extend(created_events(actor, &subcategories)?);
    Ok(NewBook {
        book,
        categories,
        subcategories,
        events,
    })
}

fn created_events<D: CatalogData>(
    actor: &Actor,
    records: &[BookRecord<D>],
) -> Result<Vec<OutboxEvent>, UseCaseError> {
    records
        .iter()
        .map(|record| {
            let fields = catalog_data::audit_fields(record);
            audit::created(actor, D::ENTITY, record.id(), fields)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::book_access::ACCESS_PERMISSION;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::InMemoryBookRepository;
    use crate::test_support::{actor, owner};

    fn scene() -> (RegisterBookUseCase, Arc<InMemoryBookRepository>) {
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        let access = BookAccess::new(books.clone(), members.clone());
        let use_case = RegisterBookUseCase::new(access, books.clone(), members);
        (use_case, books)
    }

    fn request(kind: BookKind, left_out: &[&str]) -> RegisterBookRequest {
        RegisterBookRequest {
            action_id: Uuid::now_v7(),
            name: " Empresa ".into(),
            kind,
            left_out_categories: left_out.iter().map(ToString::to_string).collect(),
        }
    }

    #[tokio::test]
    async fn a_company_book_starts_with_the_chosen_categories_and_one_audit_each() {
        let (use_case, books) = scene();
        let ana = owner(Uuid::now_v7());
        let request = request(BookKind::Business, &["Marketing", "Resgate de alto risco"]);
        let book = use_case.handle(&ana, request).await.unwrap().data.book;

        assert_eq!(book.name(), "Empresa");
        let categories = books.categories();
        assert_eq!(categories.len(), 19);
        assert!(categories.iter().all(|category| {
            category.book_id() == book.id()
                && !["Marketing", "Resgate de alto risco"].contains(&category.data().name.as_str())
        }));
        let people = categories
            .iter()
            .find(|category| category.data().name == "Pessoas");
        let subcategories = books.subcategories();
        assert_eq!(subcategories.len(), 1);
        assert_eq!(subcategories[0].data().name, "Pró-labore");
        assert_eq!(
            subcategories[0].data().category_id,
            people.map(Category::id)
        );
        let events = books.events();
        assert_eq!(events.len(), 1 + 19 + 1);
        for event in events {
            let name = &event.payload["changes"]["name"];
            assert_eq!(name, &json!({ "changed": true }));
        }
    }

    #[tokio::test]
    async fn pro_labore_goes_with_pessoas_and_a_personal_book_has_none() {
        for (kind, left_out) in [
            (BookKind::Business, vec!["Pessoas"]),
            (BookKind::Personal, vec![]),
        ] {
            let (use_case, books) = scene();
            let request = request(kind, &left_out);
            use_case
                .handle(&owner(Uuid::now_v7()), request)
                .await
                .unwrap();
            assert!(books.subcategories().is_empty(), "{kind:?}");
        }
    }

    #[tokio::test]
    async fn a_repeated_request_creates_one_book() {
        let (use_case, books) = scene();
        let ana = owner(Uuid::now_v7());
        let action_id = Uuid::now_v7();
        let mut ids = Vec::new();
        for _ in 0..2 {
            let request = RegisterBookRequest {
                action_id,
                ..request(BookKind::Personal, &[])
            };
            ids.push(use_case.handle(&ana, request).await.unwrap().data.book.id());
        }
        assert_eq!(ids[0], ids[1]);
        assert_eq!(books.categories().len(), 15);
    }

    #[tokio::test]
    async fn refusals_create_nothing() {
        let (use_case, books) = scene();
        let ana = owner(Uuid::now_v7());
        let broker = actor(ana.workspace_id(), &[ACCESS_PERMISSION]);
        let refused = use_case
            .handle(&broker, request(BookKind::Business, &[]))
            .await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        let unknown = request(BookKind::Personal, &["Marketing"]);
        let unnamed = RegisterBookRequest {
            name: " ".into(),
            ..request(BookKind::Personal, &[])
        };
        for (request, field) in [(unknown, "left_out_categories"), (unnamed, "name")] {
            let error = use_case.handle(&ana, request).await.err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        assert!(books.events().is_empty());
    }
}
