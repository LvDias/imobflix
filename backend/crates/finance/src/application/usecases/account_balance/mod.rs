pub mod check;
pub mod list;
pub mod list_moves;
pub mod register_move;
pub mod remove;
pub mod remove_move;
pub mod set;

use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::audit::AuditField;
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::{
    AccountBalanceRepository, EntryListRepository, EntryRepository,
};
use crate::enterprise::entities::{Account, AccountBalance, AccountMove, BookCatalog};

#[derive(Clone)]
pub struct AccountBalanceDesk {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    entry_list_repository: Arc<dyn EntryListRepository>,
    balances: Arc<dyn AccountBalanceRepository>,
}

pub struct MoveDetails {
    pub record: AccountMove,
    pub sender: String,
    pub receiver: String,
}

impl AccountBalanceDesk {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        entry_list_repository: Arc<dyn EntryListRepository>,
        balances: Arc<dyn AccountBalanceRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            entry_list_repository,
            balances,
        }
    }

    async fn catalog(&self, actor: &Actor, book_id: Uuid) -> Result<BookCatalog, UseCaseError> {
        let book = self.book_access.open(actor, book_id).await?;
        self.entry_repository
            .catalog(actor.workspace_id(), book.id())
            .await
    }

    async fn hidden_transfers(
        &self,
        actor: &Actor,
        book_id: Uuid,
        transfer_ids: Vec<Uuid>,
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        if transfer_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let visible_books = self.book_access.transfer_sides(actor, book_id).await?;
        let hidden = self
            .entry_list_repository
            .transfers_with_hidden_side(actor.workspace_id(), &visible_books, &transfer_ids)
            .await?;
        Ok(hidden.into_iter().collect())
    }
}

fn active_account(catalog: &BookCatalog, id: Uuid) -> Option<&Account> {
    catalog.account(id).filter(|account| !account.is_removed())
}

fn ensure_not_after(date: Date, today: Date) -> Result<(), UseCaseError> {
    if date > today {
        return Err(UseCaseError::validation("date", "Escolha um dia até hoje."));
    }
    Ok(())
}

fn move_details(catalog: &BookCatalog, record: AccountMove) -> Result<MoveDetails, UseCaseError> {
    let name = |id| {
        catalog
            .account(id)
            .map(|account| account.data().name.clone())
            .ok_or_else(|| UseCaseError::Internal("account of a movement without a record".into()))
    };
    Ok(MoveDetails {
        sender: name(record.data().from_account_id)?,
        receiver: name(record.data().to_account_id)?,
        record,
    })
}

fn balance_fields(balance: &AccountBalance) -> Vec<AuditField> {
    let data = balance.data();
    vec![
        AuditField::shown("book_id", balance.book_id().to_string()),
        AuditField::shown("account_id", data.account_id.to_string()),
        AuditField::shown("date", data.date.to_string()),
        AuditField::shown("amount_cents", data.amount_cents),
    ]
}

fn move_fields(moved: &AccountMove) -> Vec<AuditField> {
    let data = moved.data();
    vec![
        AuditField::shown("book_id", moved.book_id().to_string()),
        AuditField::shown("from_account_id", data.from_account_id.to_string()),
        AuditField::shown("to_account_id", data.to_account_id.to_string()),
        AuditField::shown("date", data.date.to_string()),
        AuditField::shown("amount_cents", data.amount.cents()),
    ]
}
