pub mod list;
pub mod remove;
pub mod save;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::AdTextRepository;
use crate::application::usecases::property::PropertyDesk;
use crate::enterprise::value_objects::{AdChannel, AdFacts, warnings};

#[derive(Clone)]
pub struct AdTextDesk {
    pub property_desk: PropertyDesk,
    pub ad_text_repository: Arc<dyn AdTextRepository>,
}

pub struct AdTextsView {
    /// Of the data of the property now: who saves sends back the one they read.
    pub source_hash: String,
    pub texts: Vec<AdTextView>,
}

pub struct AdTextView {
    pub channel: AdChannel,
    pub text: String,
    pub version: i64,
    pub has_changed_property: bool,
    pub warnings: Vec<String>,
}

impl AdTextDesk {
    async fn view(&self, actor: &Actor, property_id: Uuid) -> Result<AdTextsView, UseCaseError> {
        let property = self.property_desk.find(actor, property_id).await?.property;
        let found = self
            .ad_text_repository
            .list(actor.workspace_id(), property_id)
            .await?;
        let facts = AdFacts {
            own: property.data().own_address(),
            amounts_cents: property.data().amounts_cents(),
        };
        let texts = found.texts.into_iter().map(|saved| AdTextView {
            warnings: warnings(saved.channel, &saved.text, &facts),
            has_changed_property: saved.source_hash != found.source_hash,
            channel: saved.channel,
            text: saved.text,
            version: saved.version,
        });
        Ok(AdTextsView {
            texts: texts.collect(),
            source_hash: found.source_hash,
        })
    }
}
