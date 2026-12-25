use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;

use super::AuthorizationDesk;
use crate::application::repositories::traits::AuthorizationNotice;
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::READ;

pub struct ListAuthorizationNoticesRequest {
    pub page: PageRequest,
}

pub struct ListAuthorizationNoticesResponse {
    pub data: Vec<AuthorizationNotice>,
    pub today: Date,
    pub meta: PageMeta,
}

pub struct ListAuthorizationNoticesUseCase {
    desk: AuthorizationDesk,
}

impl ListAuthorizationNoticesUseCase {
    pub fn new(desk: AuthorizationDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAuthorizationNoticesRequest,
    ) -> Result<ListAuthorizationNoticesResponse, UseCaseError> {
        actor.require(READ)?;

        let today = clock::business_date(clock::now());
        let (data, total) = self
            .desk
            .authorization_repository
            .list_notices(
                Scope::from(actor).seen(Access::Everything),
                today,
                request.page,
            )
            .await?;
        Ok(ListAuthorizationNoticesResponse {
            data,
            today,
            meta: request.page.meta(total),
        })
    }
}
