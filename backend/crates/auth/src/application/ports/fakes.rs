use async_trait::async_trait;
use shared_kernel::UseCaseError;

use super::PasswordHasher;
use crate::enterprise::value_objects::Password;

pub struct FakePasswordHasher;

#[async_trait]
impl PasswordHasher for FakePasswordHasher {
    async fn hash(&self, password: &Password) -> Result<String, UseCaseError> {
        Ok(format!("fake:{}", password.expose()))
    }

    async fn verify(
        &self,
        password: &str,
        stored_hash: Option<&str>,
    ) -> Result<bool, UseCaseError> {
        Ok(stored_hash == Some(format!("fake:{password}").as_str()))
    }
}
