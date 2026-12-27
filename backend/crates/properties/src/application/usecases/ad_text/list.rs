use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{AdTextDesk, AdTextsView};
use crate::application::usecases::property::READ;

pub struct ListAdTextsUseCase {
    desk: AdTextDesk,
}

impl ListAdTextsUseCase {
    pub fn new(desk: AdTextDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<AdTextsView, UseCaseError> {
        actor.require(READ)?;
        self.desk.view(actor, property_id).await
    }
}
