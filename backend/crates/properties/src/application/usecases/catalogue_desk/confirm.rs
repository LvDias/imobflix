use std::collections::BTreeMap;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{
    CatalogueDesk, DeskRowView, MAX_OFFERS, OfferAudience, allow_change, audience_changes,
    checked_readers, offer_event,
};
use crate::application::repositories::traits::catalogue_desk_repository::OfferToConfirm;

/// After a plain restore (criterion 42).
pub struct ConfirmOffersUseCase {
    desk: CatalogueDesk,
}

impl ConfirmOffersUseCase {
    pub fn new(desk: CatalogueDesk) -> Self {
        Self { desk }
    }

    /// All of them or none, each with its version.
    pub async fn everyone(
        &self,
        actor: &Actor,
        offers: &[(Uuid, i64)],
    ) -> Result<Vec<DeskRowView>, UseCaseError> {
        allow_change(actor)?;
        self.confirm(actor, offers, OfferAudience::Everyone).await
    }

    /// `readers` is the whole audience that the captor saw and left.
    pub async fn chosen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
        readers: &[Uuid],
    ) -> Result<DeskRowView, UseCaseError> {
        allow_change(actor)?;
        let audience = OfferAudience::Chosen(checked_readers(actor, readers)?);
        let confirmed = self
            .confirm(actor, &[(property_id, version)], audience)
            .await?;
        let row = confirmed.into_iter().next();
        row.ok_or(UseCaseError::NotFound("property"))
    }

    async fn confirm(
        &self,
        actor: &Actor,
        offers: &[(Uuid, i64)],
        audience: OfferAudience,
    ) -> Result<Vec<DeskRowView>, UseCaseError> {
        // By id, which is the order of the locks.
        let versions: BTreeMap<Uuid, i64> = offers.iter().copied().collect();
        if versions.is_empty() || versions.len() != offers.len() || versions.len() > MAX_OFFERS {
            let message = "Escolha de 1 a 200 imóveis, cada um uma vez.";
            return Err(UseCaseError::validation("offers", message));
        }
        let mut waiting = Vec::with_capacity(versions.len());
        for (property_id, version) in versions {
            let changes = audience_changes(Some(&audience)).value("confirms_restored", true);
            waiting.push(OfferToConfirm {
                writer: self
                    .desk
                    .site
                    .property_desk
                    .writer(actor, property_id)
                    .await?,
                property_id,
                version,
                audit: offer_event(actor, AuditAction::Updated, property_id, changes)?,
            });
        }
        let repository = &self.desk.catalogue_desk_repository;
        repository.confirm(&waiting, &audience).await?;
        let ids: Vec<Uuid> = offers.iter().map(|(property_id, _)| *property_id).collect();
        let rows = repository.find(actor.workspace_id(), &ids).await?;
        self.desk.views(rows).await
    }
}
