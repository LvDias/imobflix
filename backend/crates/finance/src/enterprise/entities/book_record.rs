use std::fmt;

use shared_kernel::UseCaseError;
use uuid::Uuid;

pub trait BookRecordData: Sized {
    fn validated(self) -> Result<Self, UseCaseError>;
}

#[derive(Clone, PartialEq, Eq)]
pub struct BookRecord<D> {
    id: Uuid,
    workspace_id: Uuid,
    book_id: Uuid,
    data: D,
    version: i32,
    removed: bool,
}

impl<D: BookRecordData> BookRecord<D> {
    pub fn new(workspace_id: Uuid, book_id: Uuid, data: D) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            book_id,
            data: data.validated()?,
            version: 1,
            removed: false,
        })
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        book_id: Uuid,
        data: D,
        version: i32,
        removed: bool,
    ) -> Self {
        Self {
            id,
            workspace_id,
            book_id,
            data,
            version,
            removed,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn book_id(&self) -> Uuid {
        self.book_id
    }

    pub fn data(&self) -> &D {
        &self.data
    }

    pub fn version(&self) -> i32 {
        self.version
    }

    pub fn is_removed(&self) -> bool {
        self.removed
    }
}

impl<D> fmt::Debug for BookRecord<D> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BookRecord")
            .field("id", &self.id)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}
