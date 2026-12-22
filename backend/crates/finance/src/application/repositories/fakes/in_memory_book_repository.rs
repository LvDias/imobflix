use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::repositories::traits::{
    BookAccessRow, BookChange, BookRepository, BookViewer, NewBook,
};
use crate::enterprise::entities::{Book, Category, Subcategory};

#[derive(Default)]
pub struct InMemoryBookRepository {
    books: Mutex<Vec<Book>>,
    access: Mutex<HashSet<(Uuid, Uuid)>>,
    actions: Mutex<Vec<(Action, Uuid)>>,
    categories: Mutex<Vec<Category>>,
    subcategories: Mutex<Vec<Subcategory>>,
    events: Mutex<Vec<OutboxEvent>>,
    ids_with_entries: Mutex<Vec<Uuid>>,
}

impl InMemoryBookRepository {
    pub fn insert(&self, book: Book) {
        self.books.lock().unwrap().push(book);
    }

    pub fn grant(&self, book_id: Uuid, member_id: Uuid) {
        self.access.lock().unwrap().insert((book_id, member_id));
    }

    pub fn set_ids_with_entries(&self, ids: Vec<Uuid>) {
        *self.ids_with_entries.lock().unwrap() = ids;
    }

    pub fn categories(&self) -> Vec<Category> {
        self.categories.lock().unwrap().clone()
    }

    pub fn subcategories(&self) -> Vec<Subcategory> {
        self.subcategories.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn take(&self, expected: &Book) -> Result<(), UseCaseError> {
        let mut books = self.books.lock().unwrap();
        let index = books
            .iter()
            .position(|book| book == expected)
            .ok_or_else(|| UseCaseError::Conflict("book".into()))?;
        books.remove(index);
        Ok(())
    }
}

#[async_trait]
impl BookRepository for InMemoryBookRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
        id: Uuid,
    ) -> Result<Option<Book>, UseCaseError> {
        let books = self.list(workspace_id, viewer).await?;
        Ok(books.into_iter().find(|book| book.id() == id))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
    ) -> Result<Vec<Book>, UseCaseError> {
        let access = self.access.lock().unwrap();
        let mut books: Vec<Book> = self
            .books
            .lock()
            .unwrap()
            .iter()
            .filter(|book| book.workspace_id() == workspace_id)
            .filter(|book| match viewer {
                BookViewer::Owner => true,
                BookViewer::Member(id) => access.contains(&(book.id(), id)),
            })
            .cloned()
            .collect();
        books.sort_by_key(|book| (book.name().to_lowercase(), book.id()));
        Ok(books)
    }

    async fn access(&self, workspace_id: Uuid) -> Result<Vec<BookAccessRow>, UseCaseError> {
        let access = self.access.lock().unwrap().clone();
        let books = self.list(workspace_id, BookViewer::Owner).await?;
        Ok(access
            .into_iter()
            .filter(|(book_id, _)| books.iter().any(|book| book.id() == *book_id))
            .map(|(book_id, member_id)| BookAccessRow { book_id, member_id })
            .collect())
    }

    async fn ids_with_entries(
        &self,
        _workspace_id: Uuid,
        _book_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self.ids_with_entries.lock().unwrap().clone())
    }

    async fn create(&self, new: &NewBook, action: &Action) -> Result<Uuid, UseCaseError> {
        let mut actions = self.actions.lock().unwrap();
        if let Some((_, id)) = actions.iter().find(|(done, _)| done == action) {
            return Ok(*id);
        }
        actions.push((action.clone(), new.book.id()));
        self.insert(new.book.clone());
        self.categories
            .lock()
            .unwrap()
            .extend(new.categories.clone());
        self.subcategories
            .lock()
            .unwrap()
            .extend(new.subcategories.clone());
        self.events.lock().unwrap().extend(new.events.clone());
        Ok(new.book.id())
    }

    async fn update(&self, change: &BookChange) -> Result<Book, UseCaseError> {
        self.take(&change.before)?;
        let after = Book::restore(
            change.after.id(),
            change.after.workspace_id(),
            change.after.name().into(),
            change.after.kind(),
            change.before.version() + 1,
        );
        self.insert(after.clone());
        let mut access = self.access.lock().unwrap();
        access.retain(|(book_id, _)| *book_id != after.id());
        access.extend(change.member_ids.iter().map(|id| (after.id(), *id)));
        self.events.lock().unwrap().extend(change.events.clone());
        Ok(after)
    }

    async fn remove(&self, book: &Book, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.take(book)?;
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
