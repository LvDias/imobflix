use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PositionDesk, PositionDetails, ensure_version};
use crate::application::audit;
use crate::application::position_data::{PositionData, audit_fields};

pub struct RemovePositionRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
}

pub struct RemovePositionResponse<D> {
    pub data: PositionDetails<D>,
}

pub struct RemovePositionUseCase<D> {
    desk: PositionDesk<D>,
}

impl<D: PositionData> RemovePositionUseCase<D> {
    pub fn new(desk: PositionDesk<D>) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePositionRequest,
    ) -> Result<RemovePositionResponse<D>, UseCaseError> {
        actor.require_change()?;
        let record = self.desk.find(actor, request.book_id, request.id).await?;
        ensure_version(&record, request.version)?;
        let event = audit::deleted(actor, D::ENTITY, record.id(), audit_fields(&record))?;
        self.desk
            .position_repository
            .remove(&record, &event)
            .await?;
        Ok(RemovePositionResponse {
            data: self.desk.details_of(actor, record).await?,
        })
    }
}
