use crate::enterprise::value_objects::{PhotoKind, PhotoVersion};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedVersion {
    pub version: PhotoVersion,
    pub webp: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UnreadablePhoto;

pub trait PhotoPreparer: Send + Sync {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto>;
}
