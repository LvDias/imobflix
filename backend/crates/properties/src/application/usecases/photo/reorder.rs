use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{AlbumView, PhotoDesk};
use crate::application::audit::photo_order_event;
use crate::application::repositories::traits::PhotoOrder;
use crate::application::usecases::property::WRITE;
use crate::enterprise::value_objects::PhotoOwner;

pub struct ReorderPhotosRequest {
    pub owner: PhotoOwner,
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

        let ReorderPhotosRequest { owner, version, .. } = request;
        let workspace_id = actor.workspace_id();
        let repository = &self.desk.photo_repository;
        self.desk.allow(actor, owner).await?;
        repository.album(workspace_id, owner).await?;
        let audit = photo_order_event(actor, owner)?;
        let order = PhotoOrder {
            version,
            ids: request.photo_ids,
        };
        repository
            .reorder(workspace_id, owner, order, audit)
            .await?;
        let data = self.desk.album(actor, owner).await?;
        Ok(ReorderPhotosResponse { data })
    }
}
