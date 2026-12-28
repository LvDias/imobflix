use crate::enterprise::value_objects::{PhotoFile, PhotoKind, PhotoVersion};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedVersion {
    pub version: PhotoVersion,
    pub webp: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UnreadablePhoto;

pub trait PhotoLimits: Send + Sync {
    /// By what the beginning of the file says, without opening the pixels. False when it does not say.
    fn is_too_large(&self, file: &PhotoFile) -> bool;
}

pub trait PhotoPreparer: Send + Sync {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
        logo: Option<Vec<u8>>,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto>;

    /// Whether a kept logo can be drawn.
    fn opens(&self, _logo: &[u8]) -> bool {
        true
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnusableLogo {
    TooLarge,
    Unreadable,
}

pub trait LogoPreparer: Send + Sync {
    /// A small PNG, only with the pixels: what is kept, and what `PhotoPreparer` draws.
    fn prepare_logo(&self, sent: PhotoFile) -> Result<Vec<u8>, UnusableLogo>;
}
