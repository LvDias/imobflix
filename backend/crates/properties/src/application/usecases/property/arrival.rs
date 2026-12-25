use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, READ, WRITE};
use crate::application::audit::arrival_reviewed;
use crate::application::repositories::traits::ArrivalToReview;

/// What the broker checks in a property that came with them from an agency.
pub struct PropertyArrivalUseCase {
    desk: PropertyDesk,
}

impl PropertyArrivalUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn get(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<ArrivalToReview>, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, id).await?;
        let repository = &self.desk.property_repository;
        repository.find_arrival(actor.workspace_id(), id).await
    }

    pub async fn review(&self, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        actor.require(WRITE)?;

        self.desk.find_to_write(actor, id).await?;
        let audit = arrival_reviewed(actor, id)?;
        let repository = &self.desk.property_repository;
        repository.review_arrival(actor, id, audit).await
    }
}
