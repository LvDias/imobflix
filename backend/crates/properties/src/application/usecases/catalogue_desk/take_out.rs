use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{CatalogueDesk, DeskRowView, allow_change, audience_changes, offer_event};

pub struct TakeOutOfferUseCase {
    desk: CatalogueDesk,
}

impl TakeOutOfferUseCase {
    pub fn new(desk: CatalogueDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<DeskRowView, UseCaseError> {
        allow_change(actor)?;
        let writer = self.desk.site.property_desk.writer(actor, property_id);
        let writer = writer.await?;
        let changes = audience_changes(None);
        let audit = offer_event(actor, AuditAction::Updated, property_id, changes)?;
        let repository = &self.desk.catalogue_desk_repository;
        let taken = repository.take_out(&writer, property_id, version, audit);
        taken.await?;
        self.desk.row(actor, property_id).await
    }
}
