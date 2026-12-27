use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PositionDesk, PositionDetails};
use crate::application::action::Action;
use crate::application::audit;
use crate::application::position_data::{PositionData, audit_fields};
use crate::enterprise::entities::BookRecord;

pub struct RegisterPositionRequest<D> {
    pub book_id: Uuid,
    pub action_id: Uuid,
    pub data: D,
}

pub struct RegisterPositionResponse<D> {
    pub data: PositionDetails<D>,
}

pub struct RegisterPositionUseCase<D> {
    desk: PositionDesk<D>,
}

impl<D: PositionData> RegisterPositionUseCase<D> {
    pub fn new(desk: PositionDesk<D>) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPositionRequest<D>,
    ) -> Result<RegisterPositionResponse<D>, UseCaseError> {
        actor.require_change()?;
        let book = self.desk.book_access.open(actor, request.book_id).await?;
        let action = Action::new(actor, D::REGISTER, request.action_id);
        let repository = &self.desk.position_repository;
        let id = match repository.registered_by(&action).await? {
            Some(id) => id,
            None => {
                self.desk
                    .check_card(actor, book.id(), &request.data, None)
                    .await?;
                let record = BookRecord::new(actor.workspace_id(), book.id(), request.data)?;
                let event = audit::created(actor, D::ENTITY, record.id(), audit_fields(&record))?;
                repository.create(&record, &action, &event).await?
            }
        };
        let record = repository
            .find(actor.workspace_id(), book.id(), id)
            .await?
            .ok_or(UseCaseError::NotFound(D::ENTITY.as_str()))?;
        Ok(RegisterPositionResponse {
            data: self.desk.details_of(actor, record).await?,
        })
    }
}
