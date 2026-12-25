use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};

use crate::application::repositories::traits::RentalMonthRepository;
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::require_documents;
use crate::enterprise::entities::{MonthSums, RentalMonth};

pub struct SumAccountMonthsResponse {
    pub due_month: RentalMonth,
    pub sums: MonthSums,
}

pub struct SumAccountMonthsUseCase {
    month_repository: Arc<dyn RentalMonthRepository>,
}

impl SumAccountMonthsUseCase {
    pub fn new(month_repository: Arc<dyn RentalMonthRepository>) -> Self {
        Self { month_repository }
    }

    /// The current month without one.
    pub async fn handle(
        &self,
        actor: &Actor,
        due_month: Option<RentalMonth>,
    ) -> Result<SumAccountMonthsResponse, UseCaseError> {
        require_documents(actor)?;

        let today = clock::business_date(clock::now());
        let due_month = due_month.unwrap_or(RentalMonth::of(today));
        let rentals = self
            .month_repository
            .list_ledgers(Scope::from(actor).seen(Access::Everything))
            .await?;
        let sheets = rentals
            .iter()
            .flat_map(|one| one.ledger.sheets(&one.rental, today));
        Ok(SumAccountMonthsResponse {
            due_month,
            sums: MonthSums::of(sheets, due_month, today),
        })
    }
}
