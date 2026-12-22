use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::action::Action;
use crate::enterprise::entities::{Book, Category, Subcategory};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookViewer {
    Owner,
    Member(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookAccessRow {
    pub book_id: Uuid,
    pub member_id: Uuid,
}

pub struct NewBook {
    pub book: Book,
    pub categories: Vec<Category>,
    pub subcategories: Vec<Subcategory>,
    pub events: Vec<OutboxEvent>,
}

pub struct BookChange {
    pub before: Book,
    pub after: Book,
    pub member_ids: Vec<Uuid>,
    pub events: Vec<OutboxEvent>,
}

#[async_trait]
pub trait BookRepository: Send + Sync {
    async fn find(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
        id: Uuid,
    ) -> Result<Option<Book>, UseCaseError>;

    async fn list(&self, workspace_id: Uuid, viewer: BookViewer)
    -> Result<Vec<Book>, UseCaseError>;

    async fn access(&self, workspace_id: Uuid) -> Result<Vec<BookAccessRow>, UseCaseError>;

    async fn ids_with_entries(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn create(&self, new: &NewBook, action: &Action) -> Result<Uuid, UseCaseError>;

    async fn update(&self, change: &BookChange) -> Result<Book, UseCaseError>;

    async fn remove(&self, book: &Book, event: &OutboxEvent) -> Result<(), UseCaseError>;
}
