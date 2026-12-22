use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::{BookRepository, BookViewer};
use crate::enterprise::entities::Book;

#[derive(Default)]
pub struct InMemoryBookRepository {
    books: Mutex<Vec<Book>>,
    access: Mutex<HashSet<(Uuid, Uuid)>>,
}

impl InMemoryBookRepository {
    pub fn insert(&self, book: Book) {
        self.books.lock().unwrap().push(book);
    }

    pub fn grant(&self, book_id: Uuid, member_id: Uuid) {
        self.access.lock().unwrap().insert((book_id, member_id));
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
}
