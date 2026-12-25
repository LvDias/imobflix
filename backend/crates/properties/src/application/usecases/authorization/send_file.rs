use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{AuthorizationDesk, AuthorizationView, SentFile, read_file};
use crate::application::audit::authorization_event;
use crate::application::people::Entering;
use crate::application::repositories::traits::{AuthorizationEvent, AuthorizationUpdate};
use crate::application::usecases::document::erase_file;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::value_objects::AuthorizationEventKind;

pub struct SendAuthorizationFileRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    /// The person confirmed that the current file is erased.
    pub replaces_file: bool,
    pub file: SentFile,
}

pub struct SendAuthorizationFileResponse {
    pub data: AuthorizationView,
}

pub struct SendAuthorizationFileUseCase {
    desk: AuthorizationDesk,
}

impl SendAuthorizationFileUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendAuthorizationFileRequest,
    ) -> Result<SendAuthorizationFileResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let (property_id, id) = (request.property_id, request.id);
        let (uploaded, signed) = read_file(request.file)?;
        // Also when another one took its place: its file may have to lose the data of somebody.
        let (writer, before) = self.desk.view_to_write(actor, property_id, id).await?;
        let before = before.authorization;
        let after = before.with_file(request.version, signed.clone())?;
        let replaced = before.record().file.as_ref();
        if replaced.is_some() && !request.replaces_file {
            return Err(UseCaseError::validation(
                "replaces_file",
                "Ao trocar o arquivo assinado, o atual é apagado.",
            ));
        }
        let kind = match replaced {
            Some(_) => AuthorizationEventKind::FileReplaced,
            None => AuthorizationEventKind::FileSent,
        };
        let update = AuthorizationUpdate {
            writer: &writer,
            authorization: &after,
            entering: &Entering::default(),
            is_new_purpose: false,
            event: AuthorizationEvent {
                kind,
                fields: Vec::new(),
            },
            member_id: self.desk.property_desk.member_id(actor).await?,
            audit: authorization_event(actor, AuditAction::Updated, &after, &["file"])?,
        };
        self.desk.store(actor, uploaded, &signed).await?;
        if let Err(error) = self.desk.authorization_repository.save(update).await {
            self.desk.erase_refused(actor, Some(&signed), &error).await;
            return Err(error);
        }
        if let Some(replaced) = replaced {
            let storage = self.desk.storage.as_ref();
            erase_file(storage, actor.workspace_id(), &replaced.storage_key).await;
        }
        let data = self.desk.view(actor, property_id, id).await?;
        Ok(SendAuthorizationFileResponse { data })
    }
}
