use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::Password;

#[async_trait]
pub trait PasswordHasher: Send + Sync {
    async fn hash(&self, password: &Password) -> Result<String, UseCaseError>;

    async fn verify(&self, password: &str, stored_hash: Option<&str>)
    -> Result<bool, UseCaseError>;
}
