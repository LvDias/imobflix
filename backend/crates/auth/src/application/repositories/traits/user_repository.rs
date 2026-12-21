use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::User;
use crate::enterprise::value_objects::Email;

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, UseCaseError>;

    async fn find_by_verified_email(&self, email: &Email) -> Result<Option<User>, UseCaseError>;
}
