pub mod clean_up;
pub mod list;
pub mod preview;
pub mod register;
pub mod remove;
pub mod reveal;

use shared_kernel::{Storage, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ContactDocumentRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::ContactDocument;

pub const PERMISSION: &str = "customer:document";

async fn find(
    repository: &dyn ContactDocumentRepository,
    scope: Scope,
    id: Uuid,
) -> Result<ContactDocument, UseCaseError> {
    repository
        .find(scope, id)
        .await?
        .ok_or(UseCaseError::NotFound("contact document"))
}

pub async fn delete_file(storage: &dyn Storage, workspace_id: Uuid, key: &str) {
    if let Err(error) = storage.delete(workspace_id, key).await {
        tracing::warn!(folder = %workspace_id, %error, "a file was not deleted, will try again");
    }
}

#[cfg(test)]
mod test_support;
