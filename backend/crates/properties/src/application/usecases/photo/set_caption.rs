use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PhotoDesk, PhotoView};
use crate::application::audit::photo_event;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::Photo;

pub struct SetPhotoCaptionRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub caption: Option<String>,
}

pub struct SetPhotoCaptionResponse {
    pub data: PhotoView,
}

pub struct SetPhotoCaptionUseCase {
    desk: PhotoDesk,
}

impl SetPhotoCaptionUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetPhotoCaptionRequest,
    ) -> Result<SetPhotoCaptionResponse, UseCaseError> {
        actor.require(WRITE)?;

        let caption = Photo::caption(request.caption)?;
        let shown = self.desk.photo(actor, request.property_id, request.id);
        let photo = shown.await?.photo;
        if photo.record().caption != caption {
            let changes = AuditChanges::new().changed("caption");
            let audit = photo_event(actor, AuditAction::Updated, &photo, changes)?;
            self.desk
                .photo_repository
                .set_caption(&photo, caption, audit)
                .await?;
        }
        let data = self
            .desk
            .photo(actor, request.property_id, request.id)
            .await?;
        Ok(SetPhotoCaptionResponse { data })
    }
}
