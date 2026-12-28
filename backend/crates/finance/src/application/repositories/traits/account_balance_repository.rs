use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::enterprise::entities::{AccountBalance, AccountMove, AccountMovement, Entry};
use crate::enterprise::value_objects::CandidateReason;

pub const BALANCES_SHOWN: i64 = 12;
pub const CANDIDATES_SHOWN: i64 = 50;

pub struct AccountPosition {
    pub base: AccountBalance,
    pub movement: AccountMovement,
    pub changed_before: i64,
}

pub struct Candidate {
    pub entry: Entry,
    pub reason: CandidateReason,
    pub matches_difference: bool,
    pub is_removed: bool,
}

pub struct BalanceComparison {
    pub base: AccountBalance,
    pub movement: AccountMovement,
    pub candidates: Vec<Candidate>,
    pub candidates_total: i64,
}

#[async_trait]
pub trait AccountBalanceRepository: Send + Sync {
    /// The newest typed balances of each account, and the position up to `today` of the ones that have any.
    async fn positions(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        today: Date,
    ) -> Result<(Vec<AccountBalance>, Vec<AccountPosition>), UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        account_id: Uuid,
        date: Date,
    ) -> Result<Option<AccountBalance>, UseCaseError>;

    async fn create(
        &self,
        balance: &AccountBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        before: &AccountBalance,
        after: &AccountBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        balance: &AccountBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// `stated`, what the bank says, against the newest balance typed before its day. None without one.
    async fn compare(
        &self,
        stated: &AccountBalance,
    ) -> Result<Option<BalanceComparison>, UseCaseError>;

    async fn moves(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AccountMove>, u64), UseCaseError>;

    async fn find_move(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountMove>, UseCaseError>;

    /// The id of what this action created, now or before.
    async fn create_move(
        &self,
        new: &AccountMove,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    async fn remove_move(
        &self,
        removed: &AccountMove,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
