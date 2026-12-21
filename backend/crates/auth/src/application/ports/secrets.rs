use shared_kernel::UseCaseError;

pub trait Secrets: Send + Sync {
    fn generate_code(&self) -> Result<String, UseCaseError>;

    fn generate_token(&self) -> Result<String, UseCaseError>;

    fn hash(&self, purpose: &str, value: &str) -> String;

    fn verify(&self, purpose: &str, value: &str, stored_hash: &str) -> bool;

    fn encrypt(&self, context: &str, plaintext: &str) -> Result<Vec<u8>, UseCaseError>;

    fn decrypt(&self, context: &str, ciphertext: &[u8]) -> Result<String, UseCaseError>;
}
