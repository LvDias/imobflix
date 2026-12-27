use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{AdTextDesk, AdTextsView};
use crate::application::audit::ad_text_event;
use crate::application::repositories::traits::AdTextChange;
use crate::application::usecases::property::{READ, WRITE};
use crate::enterprise::value_objects::{AdChannel, text};

pub struct SaveAdTextRequest {
    pub property_id: Uuid,
    pub channel: AdChannel,
    /// 0 for a new one.
    pub version: i64,
    pub source_hash: String,
    pub text: String,
}

pub struct SaveAdTextUseCase {
    desk: AdTextDesk,
}

impl SaveAdTextUseCase {
    pub fn new(desk: AdTextDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SaveAdTextRequest,
    ) -> Result<AdTextsView, UseCaseError> {
        actor.require(READ)?;
        actor.require(WRITE)?;
        let (property_id, channel) = (request.property_id, request.channel);
        let desk = &self.desk.property_desk;
        desk.find_to_write(actor, property_id).await?;
        let text = text::paragraph("text", Some(request.text), channel.limit())?
            .ok_or_else(|| UseCaseError::validation("text", "Escreva o texto."))?;
        let writer = desk.writer(actor, property_id).await?;
        let action = match request.version {
            0 => AuditAction::Created,
            _ => AuditAction::Updated,
        };
        let changes = AuditChanges::new().value("channel", channel.as_str());
        let audit = ad_text_event(actor, action, property_id, changes)?;
        let change = AdTextChange {
            property_id,
            channel,
            version: request.version,
            source_hash: request.source_hash,
            text,
        };
        self.desk
            .ad_text_repository
            .save(&writer, change, audit)
            .await?;
        self.desk.view(actor, property_id).await
    }
}
