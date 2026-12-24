use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::AuthorizationDesk;
use crate::application::usecases::property::READ;
use crate::enterprise::entities::{Situation, situations};

pub struct GetAuthorizationSituationRequest {
    pub property_id: Uuid,
}

pub struct GetAuthorizationSituationResponse {
    pub data: Vec<Situation>,
}

pub struct GetAuthorizationSituationUseCase {
    desk: AuthorizationDesk,
}

impl GetAuthorizationSituationUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    /// All that `property:read` alone may know of an authorization.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetAuthorizationSituationRequest,
    ) -> Result<GetAuthorizationSituationResponse, UseCaseError> {
        actor.require(READ)?;

        let property = self.desk.property_desk.find(actor, request.property_id);
        let purpose = property.await?.property.data().purpose;
        let repository = &self.desk.authorization_repository;
        let all = repository
            .list(actor.workspace_id(), request.property_id)
            .await?;
        let today = clock::business_date(clock::now());
        Ok(GetAuthorizationSituationResponse {
            data: situations(&all, purpose, today),
        })
    }
}
