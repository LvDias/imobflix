use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::AccountBalanceDesk;
use crate::enterprise::entities::{Account, AccountBalance};

pub struct ListAccountBalancesRequest {
    pub book_id: Uuid,
    pub today: Date,
}

pub struct BalanceNow {
    pub cents: i64,
    pub changed_before: i64,
}

pub struct AccountWithBalance {
    pub account: Account,
    pub now: Option<BalanceNow>,
    pub balances: Vec<AccountBalance>,
}

pub struct ListAccountBalancesResponse {
    pub data: Vec<AccountWithBalance>,
}

pub struct ListAccountBalancesUseCase {
    desk: AccountBalanceDesk,
}

impl ListAccountBalancesUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAccountBalancesRequest,
    ) -> Result<ListAccountBalancesResponse, UseCaseError> {
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let (balances, positions) = self
            .desk
            .balances
            .positions(actor.workspace_id(), request.book_id, request.today)
            .await?;
        let data = catalog
            .accounts
            .into_iter()
            .filter(|account| !account.is_removed())
            .map(|account| {
                let id = account.id();
                AccountWithBalance {
                    now: positions
                        .iter()
                        .find(|position| position.base.data().account_id == id)
                        .map(|position| BalanceNow {
                            cents: position.movement.after(position.base.data().amount_cents),
                            changed_before: position.changed_before,
                        }),
                    balances: balances
                        .iter()
                        .filter(|balance| balance.data().account_id == id)
                        .cloned()
                        .collect(),
                    account,
                }
            })
            .collect();
        Ok(ListAccountBalancesResponse { data })
    }
}
