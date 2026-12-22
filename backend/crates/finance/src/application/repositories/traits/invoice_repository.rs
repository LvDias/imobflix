use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::invoice_change::{EntryMove, PaymentOrder};
use crate::enterprise::entities::{
    Card, Entry, InvoicePayment, InvoicePeriod, InvoiceTotals, PreviousBillingDays,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BilledDay {
    pub card_id: Uuid,
    pub billed_on: Date,
    pub totals: InvoiceTotals,
}

#[async_trait]
pub trait InvoiceRepository: Send + Sync {
    async fn previous_days(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<(Uuid, PreviousBillingDays)>, UseCaseError>;

    async fn billed_days(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<BilledDay>, UseCaseError>;

    async fn entries(
        &self,
        card: &Card,
        period: &InvoicePeriod,
    ) -> Result<Vec<Entry>, UseCaseError>;

    async fn payments(
        &self,
        card: &Card,
        closing_on: Date,
    ) -> Result<Vec<InvoicePayment>, UseCaseError>;

    async fn payment(&self, card: &Card, id: Uuid) -> Result<Option<InvoicePayment>, UseCaseError>;

    async fn billed_on(&self, entry: &Entry) -> Result<Date, UseCaseError>;

    async fn pay(&self, order: &PaymentOrder) -> Result<Uuid, UseCaseError>;

    async fn undo(
        &self,
        actor: &Actor,
        card: &Card,
        payment: &InvoicePayment,
    ) -> Result<(), UseCaseError>;

    async fn move_entry(&self, change: &EntryMove) -> Result<(), UseCaseError>;
}
