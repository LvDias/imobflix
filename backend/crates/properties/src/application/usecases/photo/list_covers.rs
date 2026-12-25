use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PhotoDesk, PhotoView, addresses};
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::READ;
use crate::enterprise::value_objects::PhotoKind;

pub struct ListCoversRequest {
    pub kind: PhotoKind,
    /// Of what has the photos.
    pub ids: Vec<Uuid>,
}

pub struct ListCoversResponse {
    pub data: HashMap<Uuid, PhotoView>,
}

pub struct ListCoversUseCase {
    desk: PhotoDesk,
}

impl ListCoversUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCoversRequest,
    ) -> Result<ListCoversResponse, UseCaseError> {
        actor.require(READ)?;

        let covers = self
            .desk
            .photo_repository
            .covers(
                Scope::from(actor).seen(Access::Everything),
                request.kind,
                &request.ids,
            )
            .await?;
        let mut data = HashMap::new();
        for photo in covers {
            let shown = PhotoView {
                is_cover: true,
                addresses: addresses(self.desk.storage.as_ref(), &photo).await?,
                photo,
            };
            data.insert(shown.photo.record().owner.id(), shown);
        }
        Ok(ListCoversResponse { data })
    }
}
