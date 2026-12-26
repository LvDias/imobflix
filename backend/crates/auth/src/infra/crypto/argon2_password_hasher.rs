use std::sync::Arc;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{Error, PasswordHasher as _, PasswordVerifier as _};
use async_trait::async_trait;
use shared_kernel::UseCaseError;
use tokio::sync::Semaphore;
use tracing::Span;

use crate::application::ports::PasswordHasher;
use crate::enterprise::value_objects::Password;

pub struct Argon2PasswordHasher {
    slots: Arc<Semaphore>,
}

impl Default for Argon2PasswordHasher {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            slots: Arc::new(Semaphore::new(cores)),
        }
    }
}

impl Argon2PasswordHasher {
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, UseCaseError> + Send + 'static,
    ) -> Result<T, UseCaseError> {
        let slot = self
            .slots
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| UseCaseError::Internal("password hashing is closed".into()))?;
        let span = Span::current();
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            span.in_scope(work)
        })
        .await
        .map_err(|_| UseCaseError::Internal("password hashing stopped".into()))?
    }
}

fn hash(password: &str) -> Result<String, UseCaseError> {
    let hash: PasswordHash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|_| UseCaseError::Internal("password hashing failed".into()))?;
    Ok(hash.to_string())
}

fn verify(password: &str, stored_hash: &str) -> Result<bool, UseCaseError> {
    let parsed = PasswordHash::new(stored_hash)
        .map_err(|_| UseCaseError::Internal("stored password hash is malformed".into()))?;
    match Argon2::default().verify_password(password.as_bytes(), &parsed) {
        Ok(()) => Ok(true),
        Err(Error::PasswordInvalid) => Ok(false),
        Err(_) => Err(UseCaseError::Internal(
            "password verification failed".into(),
        )),
    }
}

#[async_trait]
impl PasswordHasher for Argon2PasswordHasher {
    async fn hash(&self, password: &Password) -> Result<String, UseCaseError> {
        let password = password.clone();
        self.run(move || hash(password.expose())).await
    }

    async fn verify(
        &self,
        password: &str,
        stored_hash: Option<&str>,
    ) -> Result<bool, UseCaseError> {
        if password.chars().count() > Password::MAX_CHARS {
            return Ok(false);
        }
        let password = password.to_string();
        let stored_hash = stored_hash.map(str::to_string);
        self.run(move || match stored_hash {
            Some(stored_hash) => verify(&password, &stored_hash),
            None => hash(&password).map(|_| false),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn passwords_above_128_characters_never_reach_argon2() {
        let hasher = Argon2PasswordHasher::default();
        hasher.slots.close();
        let too_long = "é".repeat(129);

        assert!(!hasher.verify(&too_long, None).await.unwrap());
        assert!(!hasher.verify(&too_long, Some("any")).await.unwrap());
        assert!(hasher.verify(&too_long[2..], None).await.is_err());
    }

    #[tokio::test]
    async fn stores_argon2id_with_a_salt_per_password_and_verifies_it() {
        let hasher = Argon2PasswordHasher::default();
        let password = Password::new("senhalonga1!".into()).unwrap();

        let first = hasher.hash(&password).await.unwrap();
        let second = hasher.hash(&password).await.unwrap();

        assert!(
            first.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{first}"
        );
        assert_ne!(first, second);
        assert!(hasher.verify("senhalonga1!", Some(&first)).await.unwrap());
        assert!(!hasher.verify("senhalonga2!", Some(&first)).await.unwrap());
        assert!(!hasher.verify("senhalonga1!", None).await.unwrap());
        assert!(hasher.verify("senhalonga1!", Some("plain")).await.is_err());
    }
}
