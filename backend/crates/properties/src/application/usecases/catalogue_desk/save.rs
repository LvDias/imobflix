use shared_kernel::{Actor, AuditAction, UseCaseError};

use super::{
    CatalogueDesk, DeskRowView, OfferAudience, allow_change, audience_changes, checked_readers,
    offer_event,
};
use crate::application::repositories::traits::catalogue_desk_repository::OfferChange;
use crate::application::usecases::site_listing::save::{SaveSiteListingRequest, check_copy};

pub struct SaveOfferRequest {
    pub copy: SaveSiteListingRequest,
    pub is_on_site: bool,
    /// `None`: out of the catalogue.
    pub audience: Option<OfferAudience>,
    /// The mark of criterion 12.
    pub confirms_partners: bool,
}

pub struct SaveOfferUseCase {
    desk: CatalogueDesk,
}

impl SaveOfferUseCase {
    pub fn new(desk: CatalogueDesk) -> Self {
        Self { desk }
    }

    /// It does not confirm an offer that waits after a restore: that is `ConfirmOffersUseCase`.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: SaveOfferRequest,
    ) -> Result<DeskRowView, UseCaseError> {
        allow_change(actor)?;
        if !request.is_on_site && request.audience.is_none() {
            let message = "Escolha pelo menos um lugar.";
            return Err(UseCaseError::validation("is_on_site", message));
        }
        let audience = match request.audience {
            Some(OfferAudience::Chosen(readers)) => {
                Some(OfferAudience::Chosen(checked_readers(actor, &readers)?))
            }
            other => other,
        };
        let property_id = request.copy.property_id;
        let accepts_findings = request.copy.accepts_findings;
        let property_desk = &self.desk.site.property_desk;
        let copy = check_copy(property_desk, actor, request.copy).await?;
        let writer = property_desk.writer(actor, property_id).await?;
        let changes = audience_changes(audience.as_ref())
            .value("is_on_site", request.is_on_site)
            .value("photos", copy.photos.len())
            .value("accepts_findings", accepts_findings)
            .value("confirms_partners", request.confirms_partners);
        let audit = offer_event(actor, AuditAction::Updated, property_id, changes)?;
        let change = OfferChange {
            copy,
            is_on_site: request.is_on_site,
            audience,
            confirms_partners: request.confirms_partners,
        };
        let repository = &self.desk.catalogue_desk_repository;
        repository.save(&writer, change, audit).await?;
        self.desk.row(actor, property_id).await
    }
}
