//! The side of the captor in the catalogue between brokers: `docs/product/catalogue.md`.

mod confirm;
mod get_draft;
mod list;
mod save;
mod take_out;

use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError};
use uuid::Uuid;

pub use confirm::ConfirmOffersUseCase;
pub use get_draft::{GetOfferDraftResponse, GetOfferDraftUseCase};
pub use list::{FindOwnPropertiesUseCase, ListOffersUseCase};
pub use save::{SaveOfferRequest, SaveOfferUseCase};
pub use take_out::TakeOutOfferUseCase;

pub use crate::application::repositories::traits::catalogue_desk_repository::{
    CatalogueDeskRepository, DeskFilter, DeskOffer, DeskRow, MAX_OFFERS, MAX_READERS,
    OfferAudience, OfferHold, OwnProperty,
};
use crate::application::usecases::photo::addresses;
use crate::application::usecases::property::{MANAGE_SITE, READ};
use crate::application::usecases::site_listing::{SiteListingDesk, TemporaryImages};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskRowView {
    pub row: DeskRow,
    pub cover: TemporaryImages,
}

#[derive(Clone)]
pub struct CatalogueDesk {
    pub site: SiteListingDesk,
    pub catalogue_desk_repository: Arc<dyn CatalogueDeskRepository>,
}

impl CatalogueDesk {
    async fn view(&self, row: DeskRow) -> Result<DeskRowView, UseCaseError> {
        let cover = match &row.cover {
            Some(photo) => addresses(self.site.storage.as_ref(), photo).await?,
            None => Vec::new(),
        };
        Ok(DeskRowView { row, cover })
    }

    async fn views(&self, rows: Vec<DeskRow>) -> Result<Vec<DeskRowView>, UseCaseError> {
        let mut views = Vec::with_capacity(rows.len());
        for row in rows {
            views.push(self.view(row).await?);
        }
        Ok(views)
    }

    async fn row(&self, actor: &Actor, property_id: Uuid) -> Result<DeskRowView, UseCaseError> {
        let repository = &self.catalogue_desk_repository;
        let rows = repository
            .find(actor.workspace_id(), &[property_id])
            .await?;
        let row = rows.into_iter().next();
        self.view(row.ok_or(UseCaseError::NotFound("property"))?)
            .await
    }
}

/// An agency has no catalogue, as if it did not exist.
fn allow_look(actor: &Actor) -> Result<(), UseCaseError> {
    if actor.agency_member_id().is_some() {
        return Err(UseCaseError::NotFound("catalogue"));
    }
    actor.require(READ)
}

fn allow_change(actor: &Actor) -> Result<(), UseCaseError> {
    allow_look(actor)?;
    actor.require(MANAGE_SITE)?;
    actor.require_change()
}

fn checked_readers(actor: &Actor, readers: &[Uuid]) -> Result<Vec<Uuid>, UseCaseError> {
    let readers: BTreeSet<Uuid> = readers.iter().copied().collect();
    let message = if readers.is_empty() {
        "Adicione pelo menos um corretor."
    } else if readers.len() > MAX_READERS {
        "Escolha até 30 corretores."
    } else if readers.contains(&actor.workspace_id()) {
        "Este é o seu CRECI."
    } else {
        return Ok(readers.into_iter().collect());
    };
    Err(UseCaseError::validation("audience", message))
}

/// Who sees it, by how many and never by which accounts.
fn audience_changes(audience: Option<&OfferAudience>) -> AuditChanges {
    let (kind, readers) = match audience {
        None => ("nobody", 0),
        Some(OfferAudience::Everyone) => ("everyone", 0),
        Some(OfferAudience::Chosen(readers)) => ("chosen", readers.len()),
    };
    AuditChanges::new()
        .value("audience", kind)
        .value("readers", readers)
}

/// The id is of the property. Never with the texts.
fn offer_event(
    actor: &Actor,
    action: AuditAction,
    property_id: Uuid,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(actor, action, "catalogue_offer", property_id, changes)
        .into_event(actor.workspace_id())
}

/// Everything of the captor, for who puts it behind the catalogue.
pub struct CatalogueDeskUseCases {
    pub list: ListOffersUseCase,
    pub find_own: FindOwnPropertiesUseCase,
    pub get_draft: GetOfferDraftUseCase,
    pub save: SaveOfferUseCase,
    pub take_out: TakeOutOfferUseCase,
    pub confirm: ConfirmOffersUseCase,
}

impl CatalogueDeskUseCases {
    pub fn new(desk: &CatalogueDesk) -> Self {
        Self {
            list: ListOffersUseCase::new(desk.clone()),
            find_own: FindOwnPropertiesUseCase::new(desk.clone()),
            get_draft: GetOfferDraftUseCase::new(desk.clone()),
            save: SaveOfferUseCase::new(desk.clone()),
            take_out: TakeOutOfferUseCase::new(desk.clone()),
            confirm: ConfirmOffersUseCase::new(desk.clone()),
        }
    }
}
