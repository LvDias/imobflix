use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::ReferralDesk;
use crate::application::repositories::traits::ReferredProperty;
use crate::application::scope::{Access, Scope};
use crate::application::usecases::owner::READ_CUSTOMERS;
use crate::application::usecases::property::READ;

pub struct ListReferredPropertiesRequest {
    pub contact_id: Uuid,
    pub page: PageRequest,
}

pub struct ListReferredPropertiesResponse {
    pub data: Vec<ReferredProperty>,
    pub succeeded: u64,
    pub meta: PageMeta,
}

pub struct ListReferredPropertiesUseCase {
    desk: ReferralDesk,
}

impl ListReferredPropertiesUseCase {
    pub fn new(desk: ReferralDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListReferredPropertiesRequest,
    ) -> Result<ListReferredPropertiesResponse, UseCaseError> {
        actor.require(READ)?;
        actor.require(READ_CUSTOMERS)?;

        let contact_id = request.contact_id;
        let found = self.desk.owner_directory.list(actor, &[contact_id]).await?;
        if !found.iter().any(|contact| !contact.is_removed) {
            return Err(UseCaseError::NotFound("contact"));
        }
        let seen = Scope::from(actor).seen(Access::Everything);
        let repository = &self.desk.referral_repository;
        let found = repository
            .list_properties(seen, contact_id, request.page)
            .await?;
        Ok(ListReferredPropertiesResponse {
            data: found.data,
            succeeded: found.succeeded,
            meta: request.page.meta(found.total),
        })
    }
}
