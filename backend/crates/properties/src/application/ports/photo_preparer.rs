use crate::enterprise::value_objects::PhotoVersion;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedVersion {
    pub version: PhotoVersion,
    pub webp: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UnreadablePhoto;

pub trait PhotoPreparer: Send + Sync {
    fn prepare(&self, original: Vec<u8>) -> Result<Vec<PreparedVersion>, UnreadablePhoto>;
}
