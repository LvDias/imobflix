use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{SiteListingDesk, TemporaryImages, allow};
use crate::application::audit::site_listing_event;
use crate::application::repositories::traits::ListingDraft;
use crate::application::usecases::photo::addresses;

pub struct GetSiteListingDraftResponse {
    pub draft: ListingDraft,
    pub cover: TemporaryImages,
    /// One for each photo of the draft, in the same order. Empty for one that is not ready.
    pub images: Vec<TemporaryImages>,
}

pub struct GetSiteListingDraftUseCase {
    desk: SiteListingDesk,
}

impl GetSiteListingDraftUseCase {
    pub fn new(desk: SiteListingDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<GetSiteListingDraftResponse, UseCaseError> {
        allow(actor)?;
        let repository = &self.desk.site_listing_repository;
        let draft = repository.draft(actor.workspace_id(), property_id).await?;
        let draft = draft.ok_or(UseCaseError::NotFound("property"))?;
        let mut images = Vec::with_capacity(draft.photos.len());
        for shown in &draft.photos {
            images.push(addresses(self.desk.storage.as_ref(), &shown.photo).await?);
        }
        let cover = self.desk.view(draft.row.clone()).await?.cover;
        let changes = AuditChanges::new();
        let audit = site_listing_event(actor, AuditAction::Consulted, property_id, changes)?;
        repository.record(audit).await?;
        Ok(GetSiteListingDraftResponse {
            draft,
            cover,
            images,
        })
    }
}
