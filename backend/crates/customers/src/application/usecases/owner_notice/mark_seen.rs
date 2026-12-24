use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::OwnerNoticeRepository;

const MAX_IDS: usize = 100;

pub struct MarkOwnerNoticesSeenRequest {
    pub ids: Vec<Uuid>,
}

pub struct MarkOwnerNoticesSeenUseCase {
    notices: Arc<dyn OwnerNoticeRepository>,
}

impl MarkOwnerNoticesSeenUseCase {
    pub fn new(notices: Arc<dyn OwnerNoticeRepository>) -> Self {
        Self { notices }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MarkOwnerNoticesSeenRequest,
    ) -> Result<(), UseCaseError> {
        actor.require_change()?;
        actor.require("customer:read")?;
        actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        if request.ids.len() > MAX_IDS {
            return Err(UseCaseError::validation(
                "ids",
                "Marque no máximo 100 avisos por vez.",
            ));
        }
        self.notices.mark_seen(actor.into(), &request.ids).await
    }
}
