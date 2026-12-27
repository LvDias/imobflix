use std::sync::Arc;

use async_trait::async_trait;
use auth::PhotoCleaner;
use shared_kernel::UseCaseError;
use tokio::sync::Semaphore;

/// The profile photo and the card, for the area of our team. One at a time, whoever asks: opening a large one takes
/// some 200 MB.
pub struct PhotosWithoutMetadata(Arc<Semaphore>);

impl Default for PhotosWithoutMetadata {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(1)))
    }
}

#[async_trait]
impl PhotoCleaner for PhotosWithoutMetadata {
    async fn clean(&self, photo: Vec<u8>, width: u32) -> Result<Vec<u8>, UseCaseError> {
        let failed = || UseCaseError::Internal("no clean photo".into());
        let turn = self.0.clone().acquire_owned().await;
        let turn = turn.map_err(|_| failed())?;
        // Who gives up does not pass the turn: what is being opened goes on until the end.
        let prepared = tokio::spawn(async move {
            let _turn = turn;
            properties::prepare_portrait(photo, vec![width]).await
        });
        let prepared = prepared
            .await
            .map_err(|_| failed())?
            .map_err(|error| match error {
                UseCaseError::Validation { .. } => {
                    UseCaseError::validation("card", "Esta foto não abre.")
                }
                error => error,
            })?;
        let prepared = prepared.into_iter().next().ok_or_else(failed)?;
        Ok(prepared.webp)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// One pixel.
    const PNG: &[u8] =
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\
        \0\0\0\nIDAT\x78\x9c\x63\0\x01\0\0\x05\0\x01\x0d\x0a\x2d\xb4\0\0\0\0IEND\xae\x42\x60\x82";

    #[tokio::test]
    async fn a_photo_leaves_as_another_file_and_one_that_does_not_open_is_an_error_of_the_card() {
        let cleaner = PhotosWithoutMetadata::default();

        let clean = cleaner.clean(PNG.to_vec(), 480).await.unwrap();
        assert!(clean.starts_with(b"RIFF") && clean[8..].starts_with(b"WEBP"));

        for broken in [b"%PDF-1.7".to_vec(), PNG[..50].to_vec()] {
            let error = cleaner.clean(broken, 480).await.unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("card"));
        }
    }

    #[tokio::test]
    async fn a_photo_waits_for_the_one_before() {
        let cleaner = PhotosWithoutMetadata::default();
        let before = cleaner.0.clone().acquire_owned().await.unwrap();
        let mut waiting = Box::pin(cleaner.clean(PNG.to_vec(), 480));
        let early = tokio::time::timeout(Duration::from_millis(200), &mut waiting).await;
        assert!(early.is_err());
        drop(before);
        assert!(waiting.await.is_ok());
    }
}
