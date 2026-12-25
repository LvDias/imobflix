use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PhotoDesk, PhotoView};
use crate::application::audit::photo_event;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::Photo;
use crate::enterprise::value_objects::PhotoOwner;

pub struct SetPhotoCaptionRequest {
    pub owner: PhotoOwner,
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
        let found = self.desk.photo_to_write(actor, request.owner, request.id);
        let (writer, photo) = found.await?;
        if photo.record().caption != caption {
            let changes = AuditChanges::new().changed("caption");
            let audit = photo_event(actor, AuditAction::Updated, &photo, changes)?;
            self.desk
                .photo_repository
                .set_caption(&writer, &photo, caption, audit)
                .await?;
        }
        let data = self.desk.photo(actor, request.owner, request.id).await?;
        Ok(SetPhotoCaptionResponse { data })
    }
}
