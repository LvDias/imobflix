use shared_kernel::{Actor, AuditAction, UploadedFile, UseCaseError, clock};
use uuid::Uuid;

use super::{DocumentDesk, erase_file};
use crate::application::audit::document_event;
use crate::application::usecases::photo::send::is_refusal;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::entities::{Document, DocumentRecord};
use crate::enterprise::value_objects::DocumentKind;

pub struct RegisterDocumentRequest {
    pub property_id: Uuid,
    pub kind: DocumentKind,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct RegisterDocumentResponse {
    pub data: Document,
}

pub struct RegisterDocumentUseCase {
    desk: DocumentDesk,
}

impl RegisterDocumentUseCase {
    pub fn new(desk: DocumentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterDocumentRequest,
    ) -> Result<RegisterDocumentResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let property_desk = &self.desk.property_desk;
        let writer = property_desk.writer(actor, request.property_id).await?;
        let file = UploadedFile::parse(request.bytes)?;
        let workspace_id = actor.workspace_id();
        let document = Document::new(DocumentRecord {
            id: Uuid::now_v7(),
            workspace_id,
            property_id: request.property_id,
            kind: request.kind,
            file_name: request.file_name,
            storage_key: String::new(),
            file_type: file.file_type(),
            size_bytes: i64::try_from(file.size()).map_err(|_| UploadedFile::too_large())?,
            sent_by_member_id: self.desk.property_desk.member_id(actor).await?,
            created_at: clock::now(),
        })?;
        let audit = document_event(actor, AuditAction::Created, &document)?;

        let repository = &self.desk.document_repository;
        repository.check_room(&writer, &document).await?;
        let storage = self.desk.storage.as_ref();
        let (key, content_type) = (&document.record().storage_key, file.file_type().as_str());
        storage
            .put(workspace_id, key, file.into_bytes(), content_type)
            .await?;
        if let Err(error) = repository.register(&writer, &document, audit).await {
            if is_refusal(&error) {
                erase_file(storage, workspace_id, key).await;
            }
            return Err(error);
        }
        Ok(RegisterDocumentResponse { data: document })
    }
}
