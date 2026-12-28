use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{AccountBalanceDesk, active_account, balance_fields};
use crate::application::audit::{self, FinanceEntity};
use crate::enterprise::entities::AccountBalance;

pub struct RemoveAccountBalanceRequest {
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub date: Date,
    pub version: i32,
}

pub struct RemoveAccountBalanceResponse {
    pub data: AccountBalance,
}

pub struct RemoveAccountBalanceUseCase {
    desk: AccountBalanceDesk,
}

impl RemoveAccountBalanceUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAccountBalanceRequest,
    ) -> Result<RemoveAccountBalanceResponse, UseCaseError> {
        actor.require_change()?;
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        active_account(&catalog, request.account_id).ok_or(UseCaseError::NotFound("account"))?;
        let current = self
            .desk
            .balances
            .find(
                actor.workspace_id(),
                request.book_id,
                request.account_id,
                request.date,
            )
            .await?
            .ok_or(UseCaseError::NotFound("account balance"))?;
        if current.version() != request.version {
            return Err(UseCaseError::Conflict("account balance".into()));
        }
        let entity = FinanceEntity::AccountBalance;
        let event = audit::deleted(actor, entity, current.id(), balance_fields(&current))?;
        self.desk.balances.remove(&current, &event).await?;
        Ok(RemoveAccountBalanceResponse { data: current })
    }
}
