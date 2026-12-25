use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{MonthControl, MonthLedger, MonthRefusal, Rental};

pub struct MonthControlUpdate<'a> {
    /// As the page read it: refused when it changed after that.
    pub rental: &'a Rental,
    pub control: MonthControl,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[async_trait]
pub trait RentalMonthRepository: Send + Sync {
    /// None while the months of the rental are off.
    async fn find_ledger(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Option<MonthLedger>, UseCaseError>;
    /// Turns them on or adjusts them, and moves the version of the rental. The rules are checked with the
    /// property held.
    async fn save_control(
        &self,
        update: MonthControlUpdate<'_>,
    ) -> Result<Option<MonthRefusal>, UseCaseError>;
}
