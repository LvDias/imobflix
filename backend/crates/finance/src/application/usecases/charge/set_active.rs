use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails};
use crate::enterprise::entities::ChargeData;

pub struct SetChargeActiveRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub is_active: bool,
    pub today: Date,
}

pub struct SetChargeActiveResponse {
    pub data: ChargeDetails,
}

pub struct SetChargeActiveUseCase {
    desk: ChargeDesk,
}

impl SetChargeActiveUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetChargeActiveRequest,
    ) -> Result<SetChargeActiveResponse, UseCaseError> {
        actor.require_change()?;
        let before = self
            .desk
            .find_to_change(actor, request.book_id, request.id, request.version)
            .await?;
        let charge = if before.data().is_active == request.is_active {
            before
        } else {
            let data = ChargeData {
                is_active: request.is_active,
                ..before.data().clone()
            };
            let after = before.changed(if request.is_active {
                data.entering_from(request.today)
            } else {
                data
            })?;
            self.desk.save(actor, before, after.clone(), None).await?;
            after
        };
        Ok(SetChargeActiveResponse {
            data: self.desk.details_of(request.today, charge).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, status};

    #[tokio::test]
    async fn a_deactivated_charge_keeps_adding_and_comes_back_with_its_late_payments() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            paid_until: Some(date!(2025 - 10 - 10)),
            ..scene.data()
        });
        let use_case = SetChargeActiveUseCase::new(scene.desk.clone());
        for (version, is_active) in [(1, false), (2, true), (3, true)] {
            let request = SetChargeActiveRequest {
                book_id: scene.book_id(),
                id: charge.id(),
                version,
                is_active,
                today: TODAY,
            };
            let changed = use_case.handle(&scene.owner, request).await.unwrap().data;
            assert_eq!(changed.charge.data().is_active, is_active);
            assert_eq!(changed.late_count, 3);
        }
        assert_eq!(scene.charges.events().len(), 2);
        for (actor, expected) in scene.visitors() {
            let request = SetChargeActiveRequest {
                book_id: scene.book_id(),
                id: charge.id(),
                version: 3,
                is_active: true,
                today: TODAY,
            };
            assert_eq!(status(use_case.handle(&actor, request).await), expected);
        }
    }
}
