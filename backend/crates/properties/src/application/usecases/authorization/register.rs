use shared_kernel::{Actor, AuditAction, UploadedFile, UseCaseError, clock};
use uuid::Uuid;

use super::{AuthorizationDesk, AuthorizationForm, AuthorizationView, SentFile, read_file};
use crate::application::audit::authorization_event;
use crate::application::people::Entering;
use crate::application::repositories::traits::{AuthorizationEvent, AuthorizationUpdate};
use crate::application::scope::Writer;
use crate::application::usecases::document::erase_file;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::entities::{Authorization, AuthorizationRecord};
use crate::enterprise::value_objects::AuthorizationEventKind;

pub struct RegisterAuthorizationRequest {
    pub property_id: Uuid,
    pub action_id: Uuid,
    pub form: AuthorizationForm,
    pub file: Option<SentFile>,
}

pub struct RegisterAuthorizationResponse {
    pub data: AuthorizationView,
}

pub struct RegisterAuthorizationUseCase {
    desk: AuthorizationDesk,
}

impl RegisterAuthorizationUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    /// The data and the file, or neither.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAuthorizationRequest,
    ) -> Result<RegisterAuthorizationResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let property_desk = &self.desk.property_desk;
        let property = property_desk.find_to_write(actor, request.property_id);
        let writer = Writer::of(actor, property.await?.property.record());
        let (uploaded, signed) = request.file.map(read_file).transpose()?.unzip();
        let member_id = self.desk.property_desk.member_id(actor).await?;
        let people = self.desk.people(actor, request.property_id, &[]).await?;
        let signer_ids = people.ids("signer_ids", &request.form.signer_ids, &[], true)?;
        let authorization = Authorization::new(AuthorizationRecord {
            id: Uuid::now_v7(),
            workspace_id: actor.workspace_id(),
            property_id: request.property_id,
            action_id: request.action_id,
            terms: request.form.terms.checked()?,
            signer_ids: signer_ids.clone(),
            anonymized_signers: 0,
            file: signed,
            ended_on: None,
            registered_by_member_id: member_id,
            version: 1,
            created_at: clock::now(),
        })?;
        let repository = &self.desk.authorization_repository;
        let kept = match repository.find_repeated(&authorization).await? {
            Some(earlier) => earlier,
            None => {
                let entering = people.entering(signer_ids);
                self.register(&writer, &authorization, &entering, uploaded)
                    .await?
            }
        };
        let data = self
            .desk
            .view(actor, request.property_id, kept.record().id)
            .await?;
        Ok(RegisterAuthorizationResponse { data })
    }

    async fn register(
        &self,
        writer: &Writer<'_>,
        authorization: &Authorization,
        entering: &Entering,
        uploaded: Option<UploadedFile>,
    ) -> Result<Authorization, UseCaseError> {
        let (actor, record) = (writer.actor, authorization.record());
        let update = AuthorizationUpdate {
            writer,
            authorization,
            entering,
            is_new_purpose: true,
            event: AuthorizationEvent {
                kind: AuthorizationEventKind::Registered,
                fields: Vec::new(),
            },
            member_id: record.registered_by_member_id,
            audit: authorization_event(actor, AuditAction::Created, authorization, &[])?,
        };
        let repository = &self.desk.authorization_repository;
        let file = record.file.as_ref();
        if let (Some(uploaded), Some(signed)) = (uploaded, file) {
            repository.check(&update).await?;
            self.desk.store(actor, uploaded, signed).await?;
        }
        match repository.register(update).await {
            Ok(kept) => {
                if let Some(file) = file.filter(|_| kept.record().id != record.id) {
                    let storage = self.desk.storage.as_ref();
                    erase_file(storage, record.workspace_id, &file.storage_key).await;
                }
                Ok(kept)
            }
            Err(error) => {
                self.desk.erase_refused(actor, file, &error).await;
                Err(error)
            }
        }
    }
}
