use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{ChargePayment, Entry, RecurringCharge};

pub enum PaymentChange {
    // The action keeps the entry of the payment: removed, the payment was undone.
    Recorded(ChargePayment, Option<Action>),
    Undone(ChargePayment),
    // Expenses that wait for a payment enter or leave the book, and nothing is paid.
    Waiting,
}

pub struct ChargeChange {
    pub before: RecurringCharge,
    pub after: RecurringCharge,
    pub payment: Option<(PaymentChange, EntryBatch)>,
    // None when the routine did it: there is nobody to name.
    pub event: Option<OutboxEvent>,
}

#[async_trait]
pub trait ChargeRepository: Send + Sync {
    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<RecurringCharge>, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RecurringCharge>, UseCaseError>;

    async fn last_payments(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        charge_id: Uuid,
        limit: u32,
    ) -> Result<Vec<ChargePayment>, UseCaseError>;

    async fn create(
        &self,
        charge: &RecurringCharge,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    async fn save(&self, change: &ChargeChange) -> Result<(), UseCaseError>;

    /// What entered by itself and nobody paid, the oldest first.
    async fn waiting(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        charge_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError>;

    /// Whether somebody typed or imported what looks like the expense of this due date.
    async fn has_equal_expense(
        &self,
        charge: &RecurringCharge,
        due_date: Date,
    ) -> Result<bool, UseCaseError>;

    async fn workspaces_with_entering(&self, today: Date) -> Result<Vec<Uuid>, UseCaseError>;

    async fn workspaces_with_notices(&self) -> Result<Vec<Uuid>, UseCaseError>;

    async fn claim_email(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError>;

    async fn email_sent(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn clear_emails(&self, before: Date) -> Result<(), UseCaseError>;
}
