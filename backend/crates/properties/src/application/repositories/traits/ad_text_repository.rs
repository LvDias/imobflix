use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Writer;
use crate::enterprise::value_objects::AdChannel;

pub struct AdText {
    pub channel: AdChannel,
    pub text: String,
    /// Of the property when it was saved.
    pub source_hash: String,
    pub version: i64,
}

pub struct AdTexts {
    /// Of the property now.
    pub source_hash: String,
    pub texts: Vec<AdText>,
}

pub struct AdTextChange {
    pub property_id: Uuid,
    pub channel: AdChannel,
    pub version: i64,
    pub source_hash: String,
    pub text: String,
}

#[async_trait]
pub trait AdTextRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid, property_id: Uuid) -> Result<AdTexts, UseCaseError>;

    /// The one that is already saved, sent again after a lost answer, writes nothing.
    async fn save(
        &self,
        writer: &Writer<'_>,
        change: AdTextChange,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Without a text there is nothing to do, also after a lost answer.
    async fn remove(
        &self,
        writer: &Writer<'_>,
        property_id: Uuid,
        channel: AdChannel,
        version: i64,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
