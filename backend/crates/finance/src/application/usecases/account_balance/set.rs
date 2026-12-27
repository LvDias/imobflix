use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{AccountBalanceDesk, active_account, balance_fields, ensure_not_after};
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::enterprise::entities::{AccountBalance, AccountBalanceData};

pub struct SetAccountBalanceRequest {
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub date: Date,
    pub amount_cents: i64,
    pub version: Option<i32>,
    pub today: Date,
}

pub struct SetAccountBalanceResponse {
    pub data: AccountBalance,
}

pub struct SetAccountBalanceUseCase {
    desk: AccountBalanceDesk,
}

impl SetAccountBalanceUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetAccountBalanceRequest,
    ) -> Result<SetAccountBalanceResponse, UseCaseError> {
        actor.require_change()?;
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        active_account(&catalog, request.account_id).ok_or(UseCaseError::NotFound("account"))?;
        ensure_not_after(request.date, request.today)?;
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        let data = AccountBalanceData {
            account_id: request.account_id,
            date: request.date,
            amount_cents: request.amount_cents,
        };
        let new = AccountBalance::new(workspace_id, book_id, data.clone())?;
        let find = || {
            self.desk
                .balances
                .find(workspace_id, book_id, request.account_id, request.date)
        };
        let entity = FinanceEntity::AccountBalance;
        match (find().await?, request.version) {
            (None, None) => {
                let event = audit::created(actor, entity, new.id(), balance_fields(&new))?;
                self.desk.balances.create(&new, &event).await?;
            }
            (Some(current), None) if current.data() == &data => {}
            // The same amount too: the person looked at the bank again, and what was behind the balance is in it now.
            (Some(current), Some(version)) if version == current.version() => {
                let id = current.id();
                let changed =
                    AccountBalance::restore(id, workspace_id, book_id, data, version + 1, false);
                let fields = |balance: &AccountBalance| {
                    let mut fields = balance_fields(balance);
                    fields.push(AuditField::shown("version", balance.version()));
                    fields
                };
                let (before, after) = (fields(&current), fields(&changed));
                let event = audit::updated(actor, entity, id, before, after)?;
                self.desk
                    .balances
                    .update(&current, &changed, &event)
                    .await?;
            }
            // The screen lists only the newest ones, so it may not know this one, and reading them again would not show it.
            (Some(_), None) => {
                let message = "Este dia já tem outro saldo informado. Escolha outro dia.";
                return Err(UseCaseError::validation("date", message));
            }
            _ => return Err(UseCaseError::Conflict("account balance".into())),
        }
        let data = find()
            .await?
            .ok_or_else(|| UseCaseError::Conflict("account balance".into()))?;
        Ok(SetAccountBalanceResponse { data })
    }
}
