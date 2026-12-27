use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    pub width: u32,
    pub height: u32,
}

/// `public_key` is random and says nothing of the property nor of the photo inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePhoto {
    pub public_key: Uuid,
    pub caption: Option<String>,
    /// From the smallest to the largest, never empty.
    pub sizes: Vec<ImageSize>,
}

/// With an address signed for a few minutes, only for who is in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemporaryImage {
    pub size: ImageSize,
    pub url: String,
}

pub struct PreparedImage {
    pub size: ImageSize,
    /// WebP, without any metadata of the file that was sent.
    pub bytes: Vec<u8>,
}

#[async_trait]
pub trait PortraitPreparer: Send + Sync {
    /// One for each width, never larger than the photo. One that cannot be read is a validation error.
    async fn prepare(
        &self,
        photo: Vec<u8>,
        widths: &[u32],
    ) -> Result<Vec<PreparedImage>, UseCaseError>;
}
