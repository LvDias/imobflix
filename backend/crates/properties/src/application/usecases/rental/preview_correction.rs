use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::RentalDesk;
use super::correct::{CorrectRentalRequest, correction};
use crate::application::repositories::traits::RentalMonthRepository;
use crate::enterprise::entities::MonthMove;

/// What a correction would change in the months, without saving anything.
pub struct PreviewRentalCorrectionUseCase {
    desk: RentalDesk,
    month_repository: Arc<dyn RentalMonthRepository>,
}

impl PreviewRentalCorrectionUseCase {
    pub fn new(desk: RentalDesk, month_repository: Arc<dyn RentalMonthRepository>) -> Self {
        Self {
            desk,
            month_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectRentalRequest,
    ) -> Result<Vec<MonthMove>, UseCaseError> {
        let correction = correction(&self.desk, &*self.month_repository, actor, request).await?;
        let Some(ledger) = correction.ledger else {
            return Ok(vec![]);
        };
        let control = correction.control.as_ref().unwrap_or(&ledger.control);
        let rentals = [&correction.found.rental, &correction.after];
        Ok(ledger.moves(rentals, control, correction.found.today))
    }
}
