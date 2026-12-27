use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};

use super::{PasswordHasher, PhotoCleaner, PlatformAccess};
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

/// Who asks, as the list of the team and the entries would say it.
#[allow(dead_code, reason = "parts B1 and B2 of the CRECI check use the rest")]
#[derive(Clone, Copy)]
pub enum FakePlatformAccess {
    Outsider,
    WithoutTwoSteps,
    NotEntered,
    Entered,
}

#[async_trait]
impl PlatformAccess for FakePlatformAccess {
    async fn is_member(&self, _: &SignedInUser) -> Result<bool, UseCaseError> {
        Ok(!matches!(self, Self::Outsider))
    }

    async fn require(&self, _: &SignedInUser) -> Result<(), UseCaseError> {
        match self {
            Self::Outsider => Err(UseCaseError::NotFound("route")),
            Self::WithoutTwoSteps => Err(UseCaseError::TwoFactorRequired),
            Self::NotEntered => Err(UseCaseError::PlatformEntryRequired),
            Self::Entered => Ok(()),
        }
    }
}

/// Puts a mark in front, so that a test sees that no photo leaves as it was stored.
#[allow(dead_code, reason = "part B2 of the CRECI check uses it")]
pub struct FakePhotoCleaner;

#[async_trait]
impl PhotoCleaner for FakePhotoCleaner {
    async fn clean(&self, photo: Vec<u8>, _: u32) -> Result<Vec<u8>, UseCaseError> {
        Ok([b"clean:".to_vec(), photo].concat())
    }
}
