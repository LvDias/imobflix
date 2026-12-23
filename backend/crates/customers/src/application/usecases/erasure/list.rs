use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};

use crate::application::repositories::traits::{
    ErasureRequestFilter, ErasureRequestRepository, ListedErasure,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::ErasureStatus;

pub struct ErasureView {
    pub listed: ListedErasure,
    pub can_contest: bool,
    pub can_attach: bool,
    pub attaching_takes_the_password: bool,
    pub can_cancel: bool,
    pub can_open_document: bool,
}

pub struct ListErasuresResponse {
    pub data: Vec<ErasureView>,
    pub meta: PageMeta,
}

pub struct ListErasuresUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
}

impl ListErasuresUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        filter: ErasureRequestFilter,
        page: PageRequest,
    ) -> Result<ListErasuresResponse, UseCaseError> {
        actor.require("customer:read")?;
        let scope = Scope::from(actor);
        let who = scope.agency_member().ok_or(UseCaseError::Forbidden)?;
        let writes = actor.require("customer:write").is_ok();
        let manages = actor.require("customer:manage").is_ok();
        let now = clock::now();
        let (listed, total) = self.requests.list(scope, filter, page, now).await?;
        let data = listed
            .into_iter()
            .map(|listed| {
                let is_open = listed.status == ErasureStatus::Open;
                let is_broker = who.id == listed.broker_member_id;
                let is_manager = manages && !is_broker;
                ErasureView {
                    can_contest: writes && is_broker && is_open && listed.terms.can_contest(now),
                    can_attach: is_manager && is_open && listed.terms.can_attach(now),
                    attaching_takes_the_password: listed.terms.attaching_takes_the_password(now),
                    can_cancel: is_manager && is_open,
                    can_open_document: is_manager && listed.terms.is_attached,
                    listed,
                }
            })
            .collect();

        Ok(ListErasuresResponse {
            data,
            meta: page.meta(total),
        })
    }
}
