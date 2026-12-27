use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{CommissionDesk, CommissionDetails};
use crate::application::entry_batch::EntryBatch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewStep {
    Discard,
    Restore,
    Resolve,
}

pub struct ReviewCommissionRequest {
    pub id: Uuid,
    pub step: ReviewStep,
    pub now: OffsetDateTime,
}

pub struct ReviewCommissionResponse {
    pub data: CommissionDetails,
}

pub struct ReviewCommissionUseCase {
    desk: CommissionDesk,
}

impl ReviewCommissionUseCase {
    pub fn new(desk: CommissionDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReviewCommissionRequest,
    ) -> Result<ReviewCommissionResponse, UseCaseError> {
        actor.require_change()?;
        let (before, _) = self.desk.find(actor, request.id).await?;
        let after = match request.step {
            ReviewStep::Discard => before.discarded(request.now),
            ReviewStep::Restore => before.back_to_review(),
            ReviewStep::Resolve => before.resolved(request.now),
        }?;
        let nothing = EntryBatch::new(actor);
        self.desk
            .save(actor, &before, &after, &nothing, None)
            .await?;
        Ok(ReviewCommissionResponse {
            data: self.desk.read(actor, request.id).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::usecases::commission::scene::{NOW, Scene, closed_deal, status};
    use crate::enterprise::value_objects::CommissionStatus;

    #[tokio::test]
    async fn a_discarded_commission_goes_back_to_review_and_each_step_is_audited() {
        let scene = Scene::new();
        let id = scene.close(&closed_deal(910_000)).await;
        for (step, expected) in [
            (ReviewStep::Discard, CommissionStatus::Discarded),
            (ReviewStep::Restore, CommissionStatus::ToReview),
        ] {
            let done = scene.review(id, step).await.unwrap();
            assert_eq!(done.commission.record().status, expected);
            let again = scene.review(id, step).await;
            assert!(matches!(again, Err(UseCaseError::Refused(_))));
        }
        let changes: Vec<_> = scene
            .commissions
            .events()
            .iter()
            .map(|event| event.payload["changes"].clone())
            .collect();
        assert_eq!(
            changes,
            [
                json!({ "status": ["to_review", "discarded"] }),
                json!({ "status": ["discarded", "to_review"] }),
            ]
        );
        assert!(scene.confirm(id, 1).await.is_ok());
    }

    #[tokio::test]
    async fn only_who_opens_the_book_of_a_commission_changes_it() {
        let scene = Scene::new();
        let id = scene.close(&closed_deal(910_000)).await;
        for visitor in scene.visitors() {
            let actor = visitor.actor;
            let request = |step| ReviewCommissionRequest { id, step, now: NOW };
            let use_case = ReviewCommissionUseCase::new(scene.desk.clone());
            let discarded = use_case.handle(&actor, request(ReviewStep::Discard)).await;
            assert_eq!(status(discarded), visitor.waiting);
            if visitor.waiting == 200 {
                let restored = use_case.handle(&actor, request(ReviewStep::Restore)).await;
                assert_eq!(status(restored), 200);
            }
            let other = scene.close(&closed_deal(910_000)).await;
            scene.confirm(other, 1).await.unwrap();
            let request = ReviewCommissionRequest {
                id: other,
                step: ReviewStep::Resolve,
                now: NOW,
            };
            assert_eq!(
                status(use_case.handle(&actor, request).await),
                visitor.confirmed
            );
        }
    }
}
