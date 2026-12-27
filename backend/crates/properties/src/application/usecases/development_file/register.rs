use shared_kernel::{Actor, AuditAction, UploadedFile, UseCaseError, clock};
use uuid::Uuid;

use super::DevelopmentFileDesk;
use crate::application::audit::development_file_event;
use crate::application::usecases::document::erase_file;
use crate::application::usecases::photo::send::is_refusal;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{DevelopmentFile, DevelopmentFileRecord};
use crate::enterprise::value_objects::DevelopmentFileKind;

pub struct RegisterDevelopmentFileRequest {
    pub development_id: Uuid,
    pub kind: DevelopmentFileKind,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct RegisterDevelopmentFileResponse {
    pub data: DevelopmentFile,
}

pub struct RegisterDevelopmentFileUseCase {
    desk: DevelopmentFileDesk,
}

impl RegisterDevelopmentFileUseCase {
    pub fn new(desk: DevelopmentFileDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterDevelopmentFileRequest,
    ) -> Result<RegisterDevelopmentFileResponse, UseCaseError> {
        actor.require(WRITE)?;

        let bytes = UploadedFile::parse(request.bytes)?;
        let workspace_id = actor.workspace_id();
        let file = DevelopmentFile::new(DevelopmentFileRecord {
            id: Uuid::now_v7(),
            workspace_id,
            development_id: request.development_id,
            kind: request.kind,
            file_name: request.file_name,
            storage_key: String::new(),
            file_type: bytes.file_type(),
            size_bytes: i64::try_from(bytes.size()).map_err(|_| UploadedFile::too_large())?,
            sent_by_member_id: self.desk.property_desk.member_id(actor).await?,
            created_at: clock::now(),
        })?;
        let audit = development_file_event(actor, AuditAction::Created, &file)?;

        let repository = &self.desk.file_repository;
        repository.check_room(&file).await?;
        let storage = self.desk.storage.as_ref();
        let (key, content_type) = (&file.record().storage_key, bytes.file_type().as_str());
        storage
            .put(workspace_id, key, bytes.into_bytes(), content_type)
            .await?;
        if let Err(error) = repository.register(&file, audit).await {
            if is_refusal(&error) {
                erase_file(storage, workspace_id, key).await;
            }
            return Err(error);
        }
        Ok(RegisterDevelopmentFileResponse { data: file })
    }
}
