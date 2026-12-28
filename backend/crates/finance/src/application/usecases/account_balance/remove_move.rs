use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{AccountBalanceDesk, MoveDetails, move_details, move_fields};
use crate::application::audit::{self, FinanceEntity};

pub struct RemoveAccountMoveRequest {
    pub book_id: Uuid,
    pub id: Uuid,
}

pub struct RemoveAccountMoveResponse {
    pub data: MoveDetails,
}

pub struct RemoveAccountMoveUseCase {
    desk: AccountBalanceDesk,
}

impl RemoveAccountMoveUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAccountMoveRequest,
    ) -> Result<RemoveAccountMoveResponse, UseCaseError> {
        actor.require_change()?;
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let record = self
            .desk
            .balances
            .find_move(actor.workspace_id(), request.book_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("account move"))?;
        let entity = FinanceEntity::AccountMove;
        let event = audit::deleted(actor, entity, record.id(), move_fields(&record))?;
        self.desk.balances.remove_move(&record, &event).await?;
        Ok(RemoveAccountMoveResponse {
            data: move_details(&catalog, record)?,
        })
    }
}
