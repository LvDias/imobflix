use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{AlbumView, PhotoDesk};
use crate::application::audit::property_event;
use crate::application::repositories::traits::PhotoOrder;
use crate::application::usecases::property::WRITE;

pub struct ReorderPhotosRequest {
    pub property_id: Uuid,
    pub version: i64,
    pub photo_ids: Vec<Uuid>,
}

pub struct ReorderPhotosResponse {
    pub data: AlbumView,
}

pub struct ReorderPhotosUseCase {
    desk: PhotoDesk,
}

impl ReorderPhotosUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReorderPhotosRequest,
    ) -> Result<ReorderPhotosResponse, UseCaseError> {
        actor.require(WRITE)?;

        let property_id = request.property_id;
        let property = self.desk.property_desk.find(actor, property_id).await?;
        let changes = AuditChanges::new().changed("photo_order");
        let audit = property_event(actor, AuditAction::Updated, &property.property, changes)?;
        let order = PhotoOrder {
            version: request.version,
            ids: request.photo_ids,
        };
        self.desk
            .photo_repository
            .reorder(actor.workspace_id(), property_id, order, audit)
            .await?;
        let data = self.desk.album(actor, property_id).await?;
        Ok(ReorderPhotosResponse { data })
    }
}
