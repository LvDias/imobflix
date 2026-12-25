use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{AuthorizationDesk, AuthorizationForm, AuthorizationView};
use crate::application::audit::authorization_event;
use crate::application::repositories::traits::{AuthorizationEvent, AuthorizationUpdate};
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::value_objects::{AuthorizationEventKind, AuthorizationField};

pub struct CorrectAuthorizationRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub form: AuthorizationForm,
}

pub struct CorrectAuthorizationResponse {
    pub data: AuthorizationView,
}

pub struct CorrectAuthorizationUseCase {
    desk: AuthorizationDesk,
}

impl CorrectAuthorizationUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectAuthorizationRequest,
    ) -> Result<CorrectAuthorizationResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let (property_id, id) = (request.property_id, request.id);
        let (writer, before) = self.desk.changeable(actor, property_id, id).await?;
        // An old page is told so before anything about who is in it.
        before.at_version(request.version)?;
        let (form, earlier) = (request.form, &before.record().signer_ids);
        let people = self.desk.people(actor, property_id, earlier).await?;
        let signer_ids = people.ids("signer_ids", &form.signer_ids, earlier, true)?;
        let after = before.corrected(request.version, form.terms.checked()?, signer_ids)?;
        let fields = before.changed_fields(&after);
        if !fields.is_empty() {
            let names: Vec<_> = fields.iter().map(|field| field.as_str()).collect();
            let added = after.record().signer_ids.iter().copied();
            let added: Vec<Uuid> = added.filter(|id| !earlier.contains(id)).collect();
            let update = AuthorizationUpdate {
                writer: &writer,
                authorization: &after,
                entering: &people.entering(added),
                is_new_purpose: fields.contains(&AuthorizationField::Purpose),
                member_id: self.desk.property_desk.member_id(actor).await?,
                audit: authorization_event(actor, AuditAction::Updated, &after, &names)?,
                event: AuthorizationEvent {
                    kind: AuthorizationEventKind::Corrected,
                    fields,
                },
            };
            self.desk.authorization_repository.save(update).await?;
        }
        let data = self.desk.view(actor, property_id, id).await?;
        Ok(CorrectAuthorizationResponse { data })
    }
}
