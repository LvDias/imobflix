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
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto>;
}
