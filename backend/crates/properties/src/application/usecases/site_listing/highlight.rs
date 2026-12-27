use std::collections::HashSet;

use serde_json::json;
use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{SiteListingDesk, allow};
use crate::application::audit::site_listing_event;
use crate::application::repositories::traits::MAX_HIGHLIGHTS;
use crate::application::scope::Writer;

pub struct HighlightSiteListingsUseCase {
    desk: SiteListingDesk,
}

impl HighlightSiteListingsUseCase {
    pub fn new(desk: SiteListingDesk) -> Self {
        Self { desk }
    }

    /// All of them, in order. One that is not here stops being highlighted.
    pub async fn handle(&self, actor: &Actor, property_ids: &[Uuid]) -> Result<(), UseCaseError> {
        allow(actor)?;
        actor.require_change()?;
        let refused = |message| Err(UseCaseError::validation("property_ids", message));
        if property_ids.len() > MAX_HIGHLIGHTS {
            return refused("Você já tem 6 em destaque. Tire um antes.");
        }
        let mut seen = HashSet::new();
        if !property_ids.iter().all(|id| seen.insert(id)) {
            return refused("O mesmo imóvel veio duas vezes.");
        }
        let writer = Writer {
            actor,
            listing: None,
        };
        let changes = AuditChanges::new().value("highlights", json!(property_ids));
        let account = actor.workspace_id();
        let audit = site_listing_event(actor, AuditAction::Updated, account, changes)?;
        self.desk
            .site_listing_repository
            .highlight(&writer, property_ids, audit)
            .await
    }
}
