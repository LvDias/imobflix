use shared_kernel::{Actor, AuditAction, UploadedFile, UseCaseError, clock};
use uuid::Uuid;

use super::RentalFileDesk;
use crate::application::audit::rental_file_event;
use crate::application::usecases::document::erase_file;
use crate::application::usecases::photo::send::is_refusal;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::entities::{RentalFile, RentalFileRecord};
use crate::enterprise::value_objects::RentalFileKind;

pub struct SendRentalFileRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub kind: RentalFileKind,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct SendRentalFileResponse {
    pub data: RentalFile,
    pub sent_by: Option<String>,
}

pub struct SendRentalFileUseCase {
    desk: RentalFileDesk,
}

impl SendRentalFileUseCase {
    pub fn new(desk: RentalFileDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendRentalFileRequest,
    ) -> Result<SendRentalFileResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let property_desk = &self.desk.property_desk;
        let writer = property_desk.writer(actor, request.property_id).await?;
        let bytes = UploadedFile::parse(request.bytes)?;
        let workspace_id = actor.workspace_id();
        let member_id = self.desk.property_desk.member_id(actor).await?;
        let file = RentalFile::new(RentalFileRecord {
            id: Uuid::now_v7(),
            workspace_id,
            property_id: request.property_id,
            rental_id: request.rental_id,
            kind: request.kind,
            file_name: request.file_name,
            storage_key: String::new(),
            file_type: bytes.file_type(),
            size_bytes: i64::try_from(bytes.size()).map_err(|_| UploadedFile::too_large())?,
            sent_by_member_id: member_id,
            created_at: clock::now(),
        })?;
        let audit = rental_file_event(actor, AuditAction::Created, &file)?;
        let mut names = self.desk.property_desk.names(workspace_id).await?;

        let repository = &self.desk.rental_file_repository;
        repository.check_room(&writer, &file).await?;
        let storage = self.desk.storage.as_ref();
        let (key, content_type) = (&file.record().storage_key, bytes.file_type().as_str());
        storage
            .put(workspace_id, key, bytes.into_bytes(), content_type)
            .await?;
        if let Err(error) = repository.register(&writer, &file, audit).await {
            if is_refusal(&error) {
                erase_file(storage, workspace_id, key).await;
            }
            return Err(error);
        }
        Ok(SendRentalFileResponse {
            data: file,
            sent_by: names.remove(&member_id),
        })
    }
}
