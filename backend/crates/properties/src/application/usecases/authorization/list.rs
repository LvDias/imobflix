use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{AuthorizationDesk, AuthorizationView};
use crate::application::usecases::property::require_documents;

pub struct ListAuthorizationsRequest {
    pub property_id: Uuid,
}

pub struct ListAuthorizationsResponse {
    pub data: Vec<AuthorizationView>,
}

pub struct ListAuthorizationsUseCase {
    desk: AuthorizationDesk,
}

impl ListAuthorizationsUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAuthorizationsRequest,
    ) -> Result<ListAuthorizationsResponse, UseCaseError> {
        require_documents(actor)?;

        let data = self.desk.views(actor, request.property_id).await?;
        Ok(ListAuthorizationsResponse { data })
    }
}
