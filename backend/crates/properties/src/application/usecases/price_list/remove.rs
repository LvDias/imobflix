use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use crate::application::audit::price_list_event;
use crate::application::repositories::traits::PriceListWrite;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::WRITE;

pub struct RemovePriceListRequest {
    /// Of the development and of the price list.
    pub ids: (Uuid, Uuid),
    pub catalog_version: i64,
}

pub struct RemovePriceListUseCase {
    desk: DevelopmentDesk,
}

impl RemovePriceListUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePriceListRequest,
    ) -> Result<(), UseCaseError> {
        actor.require(WRITE)?;

        self.desk.find_price_list(actor, request.ids).await?;
        let changes = AuditChanges::new();
        let write = PriceListWrite {
            workspace_id: actor.workspace_id(),
            development_id: request.ids.0,
            price_list_id: request.ids.1,
            catalog_version: request.catalog_version,
            member_id: self.desk.property_desk.member_id(actor).await?,
            audit: price_list_event(actor, AuditAction::Deleted, request.ids, changes)?,
        };
        self.desk.price_list_repository.remove(write).await
    }
}
