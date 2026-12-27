use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{AdTextDesk, AdTextsView};
use crate::application::audit::ad_text_event;
use crate::application::usecases::property::{READ, WRITE};
use crate::enterprise::value_objects::AdChannel;

pub struct RemoveAdTextUseCase {
    desk: AdTextDesk,
}

impl RemoveAdTextUseCase {
    pub fn new(desk: AdTextDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        property_id: Uuid,
        channel: AdChannel,
        version: i64,
    ) -> Result<AdTextsView, UseCaseError> {
        actor.require(READ)?;
        actor.require(WRITE)?;
        let desk = &self.desk.property_desk;
        desk.find_to_write(actor, property_id).await?;
        let writer = desk.writer(actor, property_id).await?;
        let changes = AuditChanges::new().value("channel", channel.as_str());
        let audit = ad_text_event(actor, AuditAction::Deleted, property_id, changes)?;
        self.desk
            .ad_text_repository
            .remove(&writer, property_id, channel, version, audit)
            .await?;
        self.desk.view(actor, property_id).await
    }
}
