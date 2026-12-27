use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::RentedProperty;
use crate::application::scope::SeenBy;
use crate::enterprise::entities::{
    MonthAmounts, MonthChange, MonthControl, MonthLedger, MonthRefusal, Receipt, Rental,
    RentalMonth,
};
use crate::enterprise::value_objects::{DeductionReason, MonthFeeKind, MonthRecordKind};

pub struct MonthControlUpdate<'a> {
    /// As the page read it: refused when it changed after that.
    pub rental: &'a Rental,
    pub control: MonthControl,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

pub struct MonthUpdate<'a> {
    /// As it was just read, which may not be the one of the page any more.
    pub rental: &'a Rental,
    /// Both as the page read them. The month is 0 while nothing is stored in it.
    pub rental_version: i64,
    pub month_version: i64,
    pub month: RentalMonth,
    pub action_id: Option<Uuid>,
    pub change: MonthChange,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
    /// Whether a new fee waits for a person in the finance.
    pub sends_fees: bool,
}

pub enum MonthHistoryContent {
    Record {
        kind: MonthRecordKind,
        happened_on: Date,
        amount_cents: i64,
        late_charges_cents: i64,
        /// Never of a transfer that was removed.
        contact_id: Option<Uuid>,
        reason: Option<DeductionReason>,
        fee_kind: Option<MonthFeeKind>,
        is_removed: bool,
    },
    /// Before and after.
    AmountsChanged([MonthAmounts; 2]),
    Dismissed,
    DismissalUndone,
}

pub struct MonthHistoryLine {
    pub id: Uuid,
    pub content: MonthHistoryContent,
    /// None in what happened before the property arrived.
    pub member_id: Option<Uuid>,
    pub occurred_at: OffsetDateTime,
}

pub struct RentalLedger {
    pub property: RentedProperty,
    pub rental: Rental,
    pub ledger: MonthLedger,
}

#[async_trait]
pub trait RentalMonthRepository: Send + Sync {
    /// None while the months of the rental are off.
    async fn find_ledger(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Option<MonthLedger>, UseCaseError>;
    /// Every rental with the months on that still takes a record, only of the properties that the person sees:
    /// the list, the sums, the counts and the notices of the account all come from here. The receipts of a month
    /// come added in one, at the day of the last: the day of its transfer needs `list_receipts`. Nobody of a
    /// transfer comes.
    async fn list_ledgers(&self, seen: SeenBy) -> Result<Vec<RentalLedger>, UseCaseError>;
    /// One by one, the oldest first, each with its rental and its month.
    async fn list_receipts(
        &self,
        workspace_id: Uuid,
        months: &[(Uuid, RentalMonth)],
    ) -> Result<Vec<(Uuid, RentalMonth, Receipt)>, UseCaseError>;
    /// Turns them on or adjusts them, and moves the version of the rental. The rules are checked with the
    /// property held.
    async fn save_control(
        &self,
        update: MonthControlUpdate<'_>,
    ) -> Result<Option<MonthRefusal>, UseCaseError>;
    /// Moves only the version of the month. A repeated `action_id` changes nothing, and is only of the same
    /// person, month and kind. The rules are checked with the property held.
    async fn change_month(
        &self,
        update: MonthUpdate<'_>,
    ) -> Result<Option<MonthRefusal>, UseCaseError>;
    /// Records and changes together, the newest first.
    async fn list_changes(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
        month: RentalMonth,
        page: PageRequest,
    ) -> Result<(Vec<MonthHistoryLine>, u64), UseCaseError>;
}
