use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{ListingRowView, SiteListingDesk, allow};
use crate::application::audit::site_listing_event;

pub struct TakeOffSiteListingUseCase {
    desk: SiteListingDesk,
}

impl TakeOffSiteListingUseCase {
    pub fn new(desk: SiteListingDesk) -> Self {
        Self { desk }
    }

    /// The texts stay, for when it is chosen again.
    pub async fn handle(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<ListingRowView, UseCaseError> {
        allow(actor)?;
        actor.require_change()?;
        let writer = self.desk.property_desk.writer(actor, property_id).await?;
        let changes = AuditChanges::new().value("is_chosen", false);
        let audit = site_listing_event(actor, AuditAction::Updated, property_id, changes)?;
        self.desk
            .site_listing_repository
            .take_off(&writer, property_id, version, audit)
            .await?;
        self.desk.row(actor, property_id).await
    }
}
