use shared_kernel::UseCaseError;

use crate::application::ports::{PreparedVersion, UnreadablePhoto};
use crate::enterprise::value_objects::{PhotoFile, PhotoKind};

/// Away from the connections, and one that breaks the decoder is only one that cannot be read.
pub async fn prepare(
    work: impl FnOnce() -> Result<Vec<PreparedVersion>, UnreadablePhoto> + Send + 'static,
) -> Result<Vec<PreparedVersion>, UseCaseError> {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(versions)) => Ok(versions),
        Ok(Err(UnreadablePhoto)) | Err(_) => Err(PhotoFile::unreadable(PhotoKind::Property)),
    }
}
