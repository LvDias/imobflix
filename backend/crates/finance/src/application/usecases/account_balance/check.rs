use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{AccountBalanceDesk, active_account, ensure_not_after};
use crate::application::entry_details::EntryDetails;
use crate::enterprise::entities::{AccountBalance, AccountBalanceData, AccountMovement};
use crate::enterprise::value_objects::CandidateReason;

pub struct CheckAccountBalanceRequest {
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub date: Date,
    pub amount_cents: i64,
    pub today: Date,
}

pub struct ExplainingEntry {
    pub entry: EntryDetails,
    pub reason: CandidateReason,
    pub matches_difference: bool,
    pub is_removed: bool,
}

pub struct BalanceCheck {
    pub base: AccountBalance,
    pub movement: AccountMovement,
    pub date: Date,
    pub stated: i64,
    pub expected: i64,
    pub entries: Vec<ExplainingEntry>,
    pub entries_total: i64,
}

pub struct CheckAccountBalanceResponse {
    pub data: BalanceCheck,
}

pub struct CheckAccountBalanceUseCase {
    desk: AccountBalanceDesk,
}

impl CheckAccountBalanceUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckAccountBalanceRequest,
    ) -> Result<CheckAccountBalanceResponse, UseCaseError> {
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        active_account(&catalog, request.account_id).ok_or(UseCaseError::NotFound("account"))?;
        ensure_not_after(request.date, request.today)?;
        let data = AccountBalanceData {
            account_id: request.account_id,
            date: request.date,
            amount_cents: request.amount_cents,
        };
        let stated = AccountBalance::new(actor.workspace_id(), request.book_id, data)?;
        let found = self.desk.balances.compare(&stated).await?.ok_or_else(|| {
            UseCaseError::validation(
                "date",
                "Para conferir este dia, informe antes o saldo de um dia anterior.",
            )
        })?;
        let transfer_ids = found
            .candidates
            .iter()
            .filter_map(|candidate| candidate.entry.data().transfer_id)
            .collect();
        let hidden = self
            .desk
            .hidden_transfers(actor, request.book_id, transfer_ids)
            .await?;
        let entries = found
            .candidates
            .into_iter()
            .map(|candidate| {
                let transfer_id = candidate.entry.data().transfer_id;
                let is_hidden = transfer_id.is_some_and(|id| hidden.contains(&id));
                Ok(ExplainingEntry {
                    entry: EntryDetails::new(&catalog, candidate.entry, is_hidden)?,
                    reason: candidate.reason,
                    matches_difference: candidate.matches_difference,
                    is_removed: candidate.is_removed,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok(CheckAccountBalanceResponse {
            data: BalanceCheck {
                expected: found.movement.after(found.base.data().amount_cents),
                base: found.base,
                movement: found.movement,
                date: request.date,
                stated: request.amount_cents,
                entries,
                entries_total: found.candidates_total,
            },
        })
    }
}
