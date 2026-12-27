use async_trait::async_trait;
use auth::PhotoCleaner;
use shared_kernel::UseCaseError;

/// The profile photo and the card, for the area of our team.
pub struct PhotosWithoutMetadata;

#[async_trait]
impl PhotoCleaner for PhotosWithoutMetadata {
    async fn clean(&self, photo: Vec<u8>, width: u32) -> Result<Vec<u8>, UseCaseError> {
        let prepared = properties::prepare_portrait(photo, vec![width]).await?;
        let prepared = prepared.into_iter().next();
        let prepared = prepared.ok_or_else(|| UseCaseError::Internal("no clean photo".into()))?;
        Ok(prepared.webp)
    }
}
