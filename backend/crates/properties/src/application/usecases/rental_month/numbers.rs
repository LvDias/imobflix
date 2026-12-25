use shared_kernel::{Actor, UseCaseError};

use super::sum_account::{SumAccountMonthsResponse, SumAccountMonthsUseCase};
use crate::application::usecases::property::require_documents;
use crate::enterprise::entities::RentalMonth;

/// The sums of "Aluguéis do mês" for the dashboards.
pub struct RentalMonthNumbersUseCase {
    sum_account: SumAccountMonthsUseCase,
}

impl RentalMonthNumbersUseCase {
    pub fn new(sum_account: SumAccountMonthsUseCase) -> Self {
        Self { sum_account }
    }

    /// The current month without one.
    pub async fn handle(
        &self,
        actor: &Actor,
        due_month: Option<RentalMonth>,
    ) -> Result<SumAccountMonthsResponse, UseCaseError> {
        require_documents(actor)?;
        // The routes are closed to them by a layer that this does not go through.
        if actor.agency_member_id().is_some() {
            return Err(UseCaseError::NotFound("property"));
        }

        self.sum_account.handle(actor, due_month).await
    }
}
