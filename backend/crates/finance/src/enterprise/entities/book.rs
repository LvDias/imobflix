use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::{BookKind, text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    kind: BookKind,
    version: i32,
}

impl Book {
    pub fn new(workspace_id: Uuid, name: &str, kind: BookKind) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            name: text::required("name", name, text::NAME_MAX)?,
            kind,
            version: 1,
        })
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        kind: BookKind,
        version: i32,
    ) -> Self {
        Self {
            id,
            workspace_id,
            name,
            kind,
            version,
        }
    }

    pub fn renamed(&self, expected_version: i32, name: &str) -> Result<Self, UseCaseError> {
        if expected_version != self.version {
            return Err(UseCaseError::Conflict("book".into()));
        }
        Ok(Self {
            name: text::required("name", name, text::NAME_MAX)?,
            ..self.clone()
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> BookKind {
        self.kind
    }

    pub fn version(&self) -> i32 {
        self.version
    }
}
