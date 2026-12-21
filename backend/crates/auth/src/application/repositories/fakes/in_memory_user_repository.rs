use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::UserRepository;
use crate::enterprise::entities::User;
use crate::enterprise::value_objects::Email;

pub struct InMemoryUserRepository {
    pub users: Vec<User>,
}

#[async_trait]
impl UserRepository for InMemoryUserRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, UseCaseError> {
        Ok(self.users.iter().find(|user| user.id() == id).cloned())
    }

    async fn find_by_verified_email(&self, email: &Email) -> Result<Option<User>, UseCaseError> {
        Ok(self
            .users
            .iter()
            .find(|user| {
                user.is_email_verified() && user.email().normalized() == email.normalized()
            })
            .cloned())
    }
}
