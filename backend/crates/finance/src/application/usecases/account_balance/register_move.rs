use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{
    AccountBalanceDesk, MoveDetails, active_account, ensure_not_after, move_details, move_fields,
};
use crate::application::action::Action;
use crate::application::audit::{self, FinanceEntity};
use crate::enterprise::entities::{AccountMove, AccountMoveData};
use crate::enterprise::value_objects::Amount;

pub struct RegisterAccountMoveRequest {
    pub book_id: Uuid,
    pub action_id: Uuid,
    pub from_account_id: Uuid,
    pub to_account_id: Uuid,
    pub date: Date,
    pub amount: Amount,
    pub today: Date,
}

pub struct RegisterAccountMoveResponse {
    pub data: MoveDetails,
}

pub struct RegisterAccountMoveUseCase {
    desk: AccountBalanceDesk,
}

impl RegisterAccountMoveUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAccountMoveRequest,
    ) -> Result<RegisterAccountMoveResponse, UseCaseError> {
        actor.require_change()?;
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let action = Action::new(actor, "account_move.register", request.action_id);
        let done = self.desk.entry_list_repository.registered_by(&action);
        let id = if let Some(id) = done.await?.and_then(|ids| ids.first().copied()) {
            id
        } else {
            for (field, account_id) in [
                ("sender", request.from_account_id),
                ("receiver", request.to_account_id),
            ] {
                active_account(&catalog, account_id).ok_or_else(|| {
                    UseCaseError::validation(field, "Escolha uma opção deste livro.")
                })?;
            }
            ensure_not_after(request.date, request.today)?;
            let data = AccountMoveData {
                from_account_id: request.from_account_id,
                to_account_id: request.to_account_id,
                date: request.date,
                amount: request.amount,
            };
            let new = AccountMove::new(actor.workspace_id(), request.book_id, data)?;
            let entity = FinanceEntity::AccountMove;
            let event = audit::created(actor, entity, new.id(), move_fields(&new))?;
            self.desk
                .balances
                .create_move(&new, &action, &event)
                .await?
        };
        let record = self
            .desk
            .balances
            .find_move(actor.workspace_id(), request.book_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("account move"))?;
        Ok(RegisterAccountMoveResponse {
            data: move_details(&catalog, record)?,
        })
    }
}
