use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{AuthorizationDesk, AuthorizationView};
use crate::application::audit::authorization_event;
use crate::application::people::Entering;
use crate::application::repositories::traits::{AuthorizationEvent, AuthorizationUpdate};
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::value_objects::AuthorizationEventKind;

pub struct EndAuthorizationRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub last_day: Date,
}

pub struct EndAuthorizationResponse {
    pub data: AuthorizationView,
}

pub struct EndAuthorizationUseCase {
    desk: AuthorizationDesk,
}

impl EndAuthorizationUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EndAuthorizationRequest,
    ) -> Result<EndAuthorizationResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let (property_id, id) = (request.property_id, request.id);
        let (writer, before) = self.desk.changeable(actor, property_id, id).await?;
        let today = clock::business_date(clock::now());
        let after = before.ended(request.version, request.last_day, today)?;
        let update = AuthorizationUpdate {
            writer: &writer,
            authorization: &after,
            entering: &Entering::default(),
            is_new_purpose: false,
            event: AuthorizationEvent {
                kind: AuthorizationEventKind::Ended,
                fields: Vec::new(),
            },
            member_id: self.desk.property_desk.member_id(actor).await?,
            audit: authorization_event(actor, AuditAction::Updated, &after, &["ended_on"])?,
        };
        self.desk.authorization_repository.save(update).await?;
        let data = self.desk.view(actor, property_id, id).await?;
        Ok(EndAuthorizationResponse { data })
    }
}
