use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails};
use crate::enterprise::entities::{ChargePayment, Entry};

const PAYMENTS_SHOWN: u32 = 5;

pub struct GetChargeRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub today: Date,
}

pub struct GetChargeResponse {
    pub data: ChargeDetails,
    pub payments: Vec<(ChargePayment, Entry)>,
}

pub struct GetChargeUseCase {
    desk: ChargeDesk,
}

impl GetChargeUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetChargeRequest,
    ) -> Result<GetChargeResponse, UseCaseError> {
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        let charge = self.desk.find(actor, book_id, request.id).await?;
        let payments = self
            .desk
            .charge_repository
            .last_payments(workspace_id, book_id, charge.id(), PAYMENTS_SHOWN)
            .await?;
        let ids: Vec<Uuid> = payments.iter().map(|payment| payment.entry_id).collect();
        let entries = self
            .desk
            .entry_repository
            .find(workspace_id, book_id, &ids)
            .await?;
        let payments = payments
            .into_iter()
            .filter_map(|payment| {
                let entry = entries
                    .iter()
                    .find(|entry| entry.id() == payment.entry_id)?;
                Some((payment, entry.clone()))
            })
            .collect();
        Ok(GetChargeResponse {
            data: self.desk.details_of(request.today, charge).await?,
            payments,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, status};

    #[tokio::test]
    async fn shows_the_last_five_payments_newest_first() {
        let scene = Scene::new();
        let charge = scene.store(scene.data());
        for _ in 0..6 {
            let stored = scene.charges.charges().remove(0);
            let due_date = stored.data().next_due_date();
            scene.pay(charge.id(), due_date).await.unwrap();
        }
        let use_case = GetChargeUseCase::new(scene.desk.clone());
        for (actor, expected) in scene.visitors() {
            let request = GetChargeRequest {
                book_id: scene.book_id(),
                id: charge.id(),
                today: TODAY,
            };
            let found = use_case.handle(&actor, request).await;
            if let Ok(found) = &found {
                let months: Vec<u8> = found
                    .payments
                    .iter()
                    .map(|(payment, _)| payment.due_date.month().into())
                    .collect();
                assert_eq!(months, [7, 6, 5, 4, 3]);
            }
            assert_eq!(status(found), expected);
        }
        let elsewhere = GetChargeRequest {
            book_id: scene.personal.book.book_id,
            id: charge.id(),
            today: TODAY,
        };
        let found = use_case.handle(&scene.owner, elsewhere).await;
        assert_eq!(status(found), 404);
    }
}
