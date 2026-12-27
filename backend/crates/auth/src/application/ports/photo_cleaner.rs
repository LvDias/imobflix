use async_trait::async_trait;
use shared_kernel::UseCaseError;

#[async_trait]
pub trait PhotoCleaner: Send + Sync {
    /// WebP without metadata, turned the right way up and never larger than the photo. A 422 on
    /// `card` when it cannot be read: who asks never falls back to the bytes as they were stored.
    async fn clean(&self, photo: Vec<u8>, width: u32) -> Result<Vec<u8>, UseCaseError>;
}
