use std::sync::Arc;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::CommissionRepository;
use crate::enterprise::entities::{ClosedDeal, Commission};

pub struct RegisterCommissionRequest {
    pub workspace_id: Uuid,
    pub deal: ClosedDeal,
}

pub struct RegisterCommissionUseCase {
    commission_repository: Arc<dyn CommissionRepository>,
}

impl RegisterCommissionUseCase {
    pub fn new(commission_repository: Arc<dyn CommissionRepository>) -> Self {
        Self {
            commission_repository,
        }
    }

    pub async fn handle(&self, request: RegisterCommissionRequest) -> Result<(), UseCaseError> {
        if request.deal.fee == 0 {
            return Ok(());
        }
        let commission = Commission::new(request.workspace_id, request.deal);
        self.commission_repository.create(&commission).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::commission::scene::{Scene, closed_deal};
    use crate::enterprise::value_objects::CommissionStatus;

    #[tokio::test]
    async fn a_closing_gives_one_commission_however_often_it_arrives_and_a_zero_fee_none() {
        let scene = Scene::new();
        let deal = closed_deal(910_000);
        for _ in 0..3 {
            scene.close(&deal).await;
        }
        scene.close(&closed_deal(0)).await;
        let [commission] = &scene.commissions.commissions()[..] else {
            panic!("one commission");
        };
        assert_eq!(commission.record().status, CommissionStatus::ToReview);
        assert!(commission.record().deal == deal);
        assert!(scene.entries.entries().is_empty());
        assert!(scene.commissions.events().is_empty());
    }

    #[tokio::test]
    async fn a_repeated_closing_never_undoes_what_the_person_did() {
        let scene = Scene::new();
        let deal = closed_deal(910_000);
        let id = scene.close(&deal).await;
        scene.confirm(id, 3).await.unwrap();
        let before = scene.commissions.commissions();
        scene.close(&deal).await;
        assert_eq!(scene.commissions.commissions(), before);
        assert_eq!(scene.entries.entries().len(), 3);
    }
}
