use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{CatalogueDesk, DeskRowView, allow_look, offer_event};
use crate::application::repositories::traits::ListingDraft;
use crate::application::usecases::photo::addresses;
use crate::application::usecases::site_listing::TemporaryImages;

pub struct GetOfferDraftResponse {
    pub row: DeskRowView,
    /// The one copy that serves the site and the catalogue. Its `row` is of the site.
    pub copy: ListingDraft,
    /// One for each photo of the copy, in the same order. Empty for one that is not ready.
    pub images: Vec<TemporaryImages>,
    pub has_askers: bool,
}

pub struct GetOfferDraftUseCase {
    desk: CatalogueDesk,
}

impl GetOfferDraftUseCase {
    pub fn new(desk: CatalogueDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<GetOfferDraftResponse, UseCaseError> {
        allow_look(actor)?;
        let (workspace_id, site) = (actor.workspace_id(), &self.desk.site);
        // The version before the texts: a change in between is refused when this is saved, and never lost.
        let row = self.desk.row(actor, property_id).await?;
        let copy = site
            .site_listing_repository
            .draft(workspace_id, property_id);
        let copy = copy.await?.ok_or(UseCaseError::NotFound("property"))?;
        let mut images = Vec::with_capacity(copy.photos.len());
        for shown in &copy.photos {
            images.push(addresses(site.storage.as_ref(), &shown.photo).await?);
        }
        let repository = &self.desk.catalogue_desk_repository;
        let has_askers = repository.has_askers(workspace_id, property_id).await?;
        let changes = AuditChanges::new();
        let audit = offer_event(actor, AuditAction::Consulted, property_id, changes)?;
        site.site_listing_repository.record(audit).await?;
        Ok(GetOfferDraftResponse {
            row,
            copy,
            images,
            has_askers,
        })
    }
}
