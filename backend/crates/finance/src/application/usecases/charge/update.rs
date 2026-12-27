use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails, ChargeFields, leaving};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::PaymentChange;
use crate::enterprise::entities::ChargeData;
use crate::enterprise::value_objects::Month;

pub struct UpdateChargeRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub today: Date,
    pub fields: ChargeFields,
}

pub struct UpdateChargeResponse {
    pub data: ChargeDetails,
}

pub struct UpdateChargeUseCase {
    desk: ChargeDesk,
}

impl UpdateChargeUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateChargeRequest,
    ) -> Result<UpdateChargeResponse, UseCaseError> {
        actor.require_change()?;
        let before = self
            .desk
            .find_to_change(actor, request.book_id, request.id, request.version)
            .await?;
        let fields = request.fields;
        let last_payment = self
            .desk
            .charge_repository
            .last_payments(actor.workspace_id(), before.book_id(), before.id(), 1)
            .await?
            .pop();
        if last_payment.is_some_and(|payment| fields.paid_until < Some(payment.due_date)) {
            return Err(UseCaseError::validation(
                "paid_until",
                "Há um pagamento registrado depois desta data. Desfaça o pagamento antes.",
            ));
        }
        let restarts = before.data().paid_until.is_some() && fields.paid_until.is_none();
        let data = ChargeData {
            name: fields.name,
            payment_method: fields.payment_method,
            card_id: fields.card_id,
            amount: fields.amount,
            schedule: fields.schedule,
            category_id: fields.category_id,
            subcategory_id: fields.subcategory_id,
            responsible_id: fields.responsible_id,
            notify: fields.notify,
            paid_until: fields.paid_until,
            starts_on: if restarts {
                request.today
            } else {
                before.data().starts_on
            },
            enters_on_due: fields.enters_on_due.unwrap_or(before.data().enters_on_due),
            ..before.data().clone()
        };
        let data = if before.data().enters_on_due {
            data
        } else {
            data.entering_from(request.today)
        };
        let data = self.desk.checked(actor, before.book_id(), data).await?;
        let charge = if data == *before.data() {
            before
        } else {
            let mut waiting = self.desk.waiting(&before).await?;
            let was_paid_until = before.data().paid_until;
            let mut data = data;
            if let Some(oldest) = waiting.first()
                && was_paid_until.is_none()
                && data.paid_until.is_none()
                && data.is_past(oldest)
            {
                data.starts_on = Month::of(oldest.data().date).first_day();
            }
            waiting.retain(|entry| data.is_past(entry));
            // Only "Pago até" says that a month is not owed: new dates alone do not.
            let is_told = |date| {
                data.paid_until != was_paid_until
                    && data
                        .paid_until
                        .is_none_or(|paid| Month::of(paid) >= Month::of(date))
            };
            if !waiting.iter().all(|entry| is_told(entry.data().date)) {
                return Err(UseCaseError::Refused(
                    "Há um gasto desta cobrança em Aguardando que as novas datas deixariam de fora. \
                     Registre o pagamento dele, ou mude “Pago até” se ele não vai ser pago, \
                     e depois mude as datas."
                        .into(),
                ));
            }
            let after = before.changed(data)?;
            let batch = leaving(EntryBatch::new(actor), waiting)?;
            let payment = Some((PaymentChange::Waiting, batch));
            self.desk
                .save(actor, before, after.clone(), payment)
                .await?;
            after
        };
        Ok(UpdateChargeResponse {
            data: self.desk.details_of(request.today, charge).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, field, fields, status};
    use crate::test_support::{cents, monthly};

    async fn update(
        scene: &Scene,
        id: Uuid,
        version: i32,
        data: ChargeData,
    ) -> Result<ChargeDetails, UseCaseError> {
        let request = UpdateChargeRequest {
            book_id: scene.book_id(),
            id,
            version,
            today: TODAY,
            fields: fields(data),
        };
        UpdateChargeUseCase::new(scene.desk.clone())
            .handle(&scene.owner, request)
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn a_change_moves_the_dates_and_an_old_version_is_refused() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            starts_on: date!(2026 - 01 - 01),
            external_reference: Some("linha 4".into()),
            ..scene.data()
        });
        let data = ChargeData {
            schedule: monthly(20, 15),
            amount: cents(900),
            ..charge.data().clone()
        };
        let changed = update(&scene, charge.id(), 1, data.clone()).await.unwrap();
        assert_eq!(changed.next_due_date, Some(date!(2026 - 01 - 20)));
        assert!(*changed.charge.data() == data);
        assert_eq!(changed.charge.version(), 2);
        let stale = update(&scene, charge.id(), 1, data.clone()).await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        let same = update(&scene, charge.id(), 2, data).await.unwrap();
        assert_eq!(same.charge.version(), 2);
        assert_eq!(scene.charges.events().len(), 1);
    }

    #[tokio::test]
    async fn emptying_paid_until_starts_again_from_today() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            starts_on: date!(2025 - 01 - 01),
            paid_until: Some(date!(2025 - 03 - 10)),
            ..scene.data()
        });
        let data = ChargeData {
            paid_until: None,
            ..charge.data().clone()
        };
        let changed = update(&scene, charge.id(), 1, data).await.unwrap();
        assert_eq!(changed.next_due_date, Some(date!(2026 - 02 - 10)));
        assert_eq!(changed.late_count, 0);
    }

    #[tokio::test]
    async fn paid_until_never_goes_behind_a_recorded_payment() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            paid_until: Some(date!(2025 - 11 - 10)),
            ..scene.data()
        });
        scene.pay(charge.id(), date!(2025 - 12 - 10)).await.unwrap();
        for (paid_until, refused) in [
            (None, true),
            (Some(date!(2025 - 12 - 09)), true),
            (Some(date!(2025 - 12 - 10)), false),
        ] {
            let data = ChargeData {
                paid_until,
                ..charge.data().clone()
            };
            let result = field(update(&scene, charge.id(), 2, data).await);
            assert_eq!(result.as_deref(), refused.then_some("paid_until"));
        }
    }

    #[tokio::test]
    async fn an_ended_charge_does_not_change() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            ended_on: Some(TODAY),
            ..scene.data()
        });
        let data = ChargeData {
            amount: cents(1),
            ..charge.data().clone()
        };
        let refused = update(&scene, charge.id(), 1, data).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        let use_case = UpdateChargeUseCase::new(scene.desk.clone());
        for (actor, expected) in scene.visitors() {
            let request = UpdateChargeRequest {
                book_id: scene.book_id(),
                id: charge.id(),
                version: 1,
                today: TODAY,
                fields: fields(scene.data()),
            };
            let expected = if expected == 200 { 409 } else { expected };
            assert_eq!(status(use_case.handle(&actor, request).await), expected);
        }
    }
}
