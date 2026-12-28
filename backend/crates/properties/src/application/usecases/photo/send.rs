use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Actor, AuditAction, AuditChanges, OutboxEvent, UseCaseError, clock};
use tracing::Span;
use uuid::Uuid;

use super::{PhotoDesk, PhotoView, erase_files};
use crate::application::audit::photo_event;
use crate::application::repositories::traits::Registered;
use crate::application::scope::Writer;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{Photo, PhotoRecord};
use crate::enterprise::value_objects::{PhotoFile, PhotoOwner, PhotoStatus};

pub struct SendPhotoRequest {
    pub owner: PhotoOwner,
    pub action_id: Uuid,
    pub batch_id: Uuid,
    pub batch_place: i16,
    pub bytes: Vec<u8>,
}

pub struct SendPhotoResponse {
    pub data: PhotoView,
}

pub struct SendPhotoUseCase {
    desk: PhotoDesk,
}

impl SendPhotoUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendPhotoRequest,
    ) -> Result<SendPhotoResponse, UseCaseError> {
        actor.require(WRITE)?;

        let writer = self.desk.writer(actor, request.owner).await?;
        let kind = request.owner.kind();
        let file = PhotoFile::parse(request.bytes, kind)?;
        let limits = self.desk.photo_limits.clone();
        let span = Span::current();
        // A decoder may panic with a damaged file, and that must not take the connection with it.
        let looked = tokio::task::spawn_blocking(move || {
            span.in_scope(|| (limits.is_too_large(&file), file))
        });
        let Ok((is_too_large, file)) = looked.await else {
            return Err(PhotoFile::unreadable(kind));
        };
        if is_too_large {
            return Err(PhotoFile::too_many_pixels(kind));
        }
        let mut sha256 = [0; 32];
        sha256.copy_from_slice(digest(&SHA256, file.bytes()).as_ref());
        let photo = Photo::new(PhotoRecord {
            id: Uuid::now_v7(),
            workspace_id: actor.workspace_id(),
            owner: request.owner,
            file_id: Uuid::now_v7(),
            action_id: request.action_id,
            sent_by_member_id: self.desk.property_desk.member_id(actor).await?,
            batch_id: request.batch_id,
            batch_place: request.batch_place,
            status: PhotoStatus::Preparing,
            caption: None,
            photo_type: file.photo_type(),
            sha256,
            size_bytes: i64::try_from(file.bytes().len())
                .map_err(|_| PhotoFile::too_large(kind))?,
            versions: Vec::new(),
            logo_version: 0,
            created_at: clock::now(),
        })?;
        let audit = photo_event(actor, AuditAction::Created, &photo, AuditChanges::new())?;

        let id = match self
            .desk
            .photo_repository
            .check_room(&writer, &photo)
            .await?
        {
            Registered::Repeated(id) => id,
            Registered::New => self.store(&writer, &photo, file, audit).await?,
        };
        let data = self.desk.photo(actor, request.owner, id).await?;
        Ok(SendPhotoResponse { data })
    }

    async fn store(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        file: PhotoFile,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let storage = self.desk.storage.as_ref();
        let content_type = file.photo_type().as_str();
        let workspace_id = photo.record().workspace_id;
        let key = photo.original_key();
        storage
            .put(workspace_id, &key, file.into_bytes(), content_type)
            .await?;
        match self
            .desk
            .photo_repository
            .register(writer, photo, audit)
            .await
        {
            Ok(Registered::New) => Ok(photo.record().id),
            Ok(Registered::Repeated(id)) => {
                erase_files(storage, photo).await;
                Ok(id)
            }
            Err(error) => {
                if is_refusal(&error) {
                    erase_files(storage, photo).await;
                }
                Err(error)
            }
        }
    }
}

/// After any other error the photo may have been recorded, and the cleanup takes the file of one that was not.
pub fn is_refusal(error: &UseCaseError) -> bool {
    matches!(
        error,
        UseCaseError::NotFound(_)
            | UseCaseError::Forbidden
            | UseCaseError::Conflict(_)
            | UseCaseError::Refused(_)
            | UseCaseError::Validation { .. }
            | UseCaseError::LimitReached { .. }
    )
}
