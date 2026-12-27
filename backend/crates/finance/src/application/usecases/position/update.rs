use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PositionDesk, PositionDetails, ensure_version};
use crate::application::audit;
use crate::application::position_data::{PositionData, audit_fields};
use crate::enterprise::entities::BookRecord;

pub struct UpdatePositionRequest<D> {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub data: D,
}

pub struct UpdatePositionResponse<D> {
    pub data: PositionDetails<D>,
}

pub struct UpdatePositionUseCase<D> {
    desk: PositionDesk<D>,
}

impl<D: PositionData> UpdatePositionUseCase<D> {
    pub fn new(desk: PositionDesk<D>) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePositionRequest<D>,
    ) -> Result<UpdatePositionResponse<D>, UseCaseError> {
        actor.require_change()?;
        let before = self.desk.find(actor, request.book_id, request.id).await?;
        ensure_version(&before, request.version)?;
        let kept = before.data().card_id();
        self.desk
            .check_card(actor, before.book_id(), &request.data, kept)
            .await?;
        let data = request.data.changed_from(before.data()).validated()?;
        if data == *before.data() {
            return Ok(UpdatePositionResponse {
                data: self.desk.details_of(actor, before).await?,
            });
        }
        let after = BookRecord::restore(
            before.id(),
            before.workspace_id(),
            before.book_id(),
            data,
            before.version() + 1,
            false,
        );
        let event = audit::updated(
            actor,
            D::ENTITY,
            before.id(),
            audit_fields(&before),
            audit_fields(&after),
        )?;
        self.desk
            .position_repository
            .update(&before, &after, &event)
            .await?;
        Ok(UpdatePositionResponse {
            data: self.desk.details_of(actor, after).await?,
        })
    }
}
