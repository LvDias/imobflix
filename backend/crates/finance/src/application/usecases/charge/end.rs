use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails, leaving};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::PaymentChange;
use crate::enterprise::entities::ChargeData;

pub struct EndChargeRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub today: Date,
}

pub struct EndChargeResponse {
    pub data: ChargeDetails,
}

pub struct EndChargeUseCase {
    desk: ChargeDesk,
}

impl EndChargeUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EndChargeRequest,
    ) -> Result<EndChargeResponse, UseCaseError> {
        actor.require_change()?;
        let before = self
            .desk
            .find_to_change(actor, request.book_id, request.id, request.version)
            .await?;
        let after = before.changed(ChargeData {
            ended_on: Some(request.today),
            ..before.data().clone()
        })?;
        let batch = leaving(EntryBatch::new(actor), self.desk.waiting(&before).await?)?;
        let payment = Some((PaymentChange::Waiting, batch));
        self.desk
            .save(actor, before, after.clone(), payment)
            .await?;
        Ok(EndChargeResponse {
            data: self.desk.details_of(request.today, after).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, status};
    use crate::enterprise::entities::ChargeStatus;

    #[tokio::test]
    async fn the_late_amount_stops_on_the_day_and_there_is_no_reopening() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            paid_until: Some(date!(2025 - 10 - 10)),
            ..scene.data()
        });
        let use_case = EndChargeUseCase::new(scene.desk.clone());
        let request = |version| EndChargeRequest {
            book_id: scene.book_id(),
            id: charge.id(),
            version,
            today: TODAY,
        };
        for (actor, expected) in scene.visitors() {
            if expected != 200 {
                assert_eq!(status(use_case.handle(&actor, request(1)).await), expected);
            }
        }
        let ended = use_case.handle(&scene.owner, request(1)).await.unwrap();
        assert_eq!(ended.data.status, ChargeStatus::Ended);
        assert_eq!(ended.data.next_due_date, None);
        assert_eq!(ended.data.next_notice_date, None);
        let much_later = date!(2030 - 01 - 01);
        let kept = scene.desk.details_of(much_later, ended.data.charge).await;
        assert_eq!(kept.unwrap().late_total, 45_000);

        for version in [1, 2] {
            let again = use_case.handle(&scene.owner, request(version)).await;
            assert_eq!(status(again), 409);
        }
        let paid = scene.pay(charge.id(), date!(2025 - 11 - 10)).await;
        assert!(matches!(paid, Err(UseCaseError::Refused(_))));
        assert!(scene.entries.entries().is_empty());
    }
}
