pub mod list;
pub mod remove;
pub mod reveal;
pub mod send;

use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::property::PropertyDesk;
use crate::application::repositories::traits::{RentalFileRepository, RentalRepository};
use crate::enterprise::entities::{Rental, RentalFile};

#[derive(Clone)]
pub struct RentalFileDesk {
    pub property_desk: PropertyDesk,
    pub rental_repository: Arc<dyn RentalRepository>,
    pub rental_file_repository: Arc<dyn RentalFileRepository>,
    pub storage: Arc<dyn Storage>,
}

impl RentalFileDesk {
    async fn rental(
        &self,
        actor: &Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Rental, UseCaseError> {
        self.property_desk.allow(actor, property_id).await?;
        let found = self
            .rental_repository
            .find(actor.workspace_id(), property_id, id);
        found
            .await?
            .ok_or(UseCaseError::NotFound("property rental"))
    }

    async fn file(
        &self,
        actor: &Actor,
        [property_id, rental_id, id]: [Uuid; 3],
    ) -> Result<RentalFile, UseCaseError> {
        self.rental(actor, property_id, rental_id).await?;
        let files = self
            .rental_file_repository
            .list(actor.workspace_id(), rental_id);
        let mut files = files.await?.into_iter();
        files
            .find(|file| file.record().id == id)
            .ok_or(UseCaseError::NotFound("property rental file"))
    }
}
