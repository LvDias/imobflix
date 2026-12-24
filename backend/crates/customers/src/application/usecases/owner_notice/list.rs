use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::OwnerNoticeRepository;
use crate::enterprise::entities::OwnerNotice;

pub struct ListOwnerNoticesRequest {
    pub only_unseen: bool,
    pub page: PageRequest,
}

pub struct ListOwnerNoticesResponse {
    pub data: Vec<OwnerNotice>,
    pub meta: PageMeta,
}

pub struct ListOwnerNoticesUseCase {
    notices: Arc<dyn OwnerNoticeRepository>,
}

impl ListOwnerNoticesUseCase {
    pub fn new(notices: Arc<dyn OwnerNoticeRepository>) -> Self {
        Self { notices }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOwnerNoticesRequest,
    ) -> Result<ListOwnerNoticesResponse, UseCaseError> {
        actor.require("customer:read")?;
        actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let ListOwnerNoticesRequest { only_unseen, page } = request;
        let (data, total) = self.notices.list(actor.into(), only_unseen, page).await?;

        Ok(ListOwnerNoticesResponse {
            data,
            meta: page.meta(total),
        })
    }
}
