use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::PaymentChange;

pub struct UndoChargePaymentRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub payment_id: Uuid,
    pub today: Date,
}

pub struct UndoChargePaymentResponse {
    pub data: ChargeDetails,
}

pub struct UndoChargePaymentUseCase {
    desk: ChargeDesk,
}

impl UndoChargePaymentUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoChargePaymentRequest,
    ) -> Result<UndoChargePaymentResponse, UseCaseError> {
        actor.require_change()?;
        let before = self.desk.find(actor, request.book_id, request.id).await?;
        let last = self
            .desk
            .charge_repository
            .last_payments(actor.workspace_id(), before.book_id(), before.id(), 1)
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("charge payment"))?;
        if last.id != request.payment_id {
            return Err(UseCaseError::Refused(
                "Só o último pagamento pode ser desfeito. Confira os últimos pagamentos.".into(),
            ));
        }
        let entry = self
            .desk
            .entry_repository
            .find(actor.workspace_id(), before.book_id(), &[last.entry_id])
            .await?
            .pop()
            .ok_or_else(|| UseCaseError::Conflict("entry".into()))?;
        if entry.data().invoice_payment_id.is_some() {
            return Err(UseCaseError::Refused(
                "Este gasto está em uma fatura paga. Desfaça o pagamento da fatura primeiro."
                    .into(),
            ));
        }
        if entry.data().transfer_id.is_some() {
            return Err(UseCaseError::Refused(
                "Este gasto está pareado com um lançamento de outro livro. Desfaça o par primeiro."
                    .into(),
            ));
        }
        let after = before.payment_undone(&last, request.today)?;
        let batch = EntryBatch::new(actor).remove(entry);
        let payment = Some((PaymentChange::Undone(last), batch));
        self.desk
            .save(actor, before, after.clone(), payment)
            .await?;
        Ok(UndoChargePaymentResponse {
            data: self.desk.details_of(request.today, after).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::repositories::traits::{ChargeRepository, EntryRepository};
    use crate::application::usecases::charge::scene::{Scene, TODAY, status};
    use crate::enterprise::entities::{ChargeData, ChargePayment, EntryData};
    use crate::enterprise::value_objects::{EntryStatus, PaymentMethod};

    async fn last(scene: &Scene, charge_id: Uuid) -> ChargePayment {
        let workspace_id = scene.owner.workspace_id();
        let payments = scene
            .charges
            .last_payments(workspace_id, scene.book_id(), charge_id, 1);
        payments.await.unwrap().remove(0)
    }

    fn request(scene: &Scene, payment: &ChargePayment) -> UndoChargePaymentRequest {
        UndoChargePaymentRequest {
            book_id: scene.book_id(),
            id: payment.charge_id,
            payment_id: payment.id,
            today: TODAY,
        }
    }

    #[tokio::test]
    async fn the_last_payment_goes_back_one_cycle_at_a_time() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            paid_until: Some(date!(2025 - 11 - 10)),
            ..scene.data()
        });
        let use_case = UndoChargePaymentUseCase::new(scene.desk.clone());
        scene.pay(charge.id(), date!(2025 - 12 - 10)).await.unwrap();
        let first = last(&scene, charge.id()).await;
        scene.pay(charge.id(), date!(2026 - 01 - 10)).await.unwrap();
        let second = last(&scene, charge.id()).await;

        let not_last = use_case.handle(&scene.owner, request(&scene, &first)).await;
        assert!(matches!(not_last, Err(UseCaseError::Refused(_))));
        for (actor, expected) in scene.visitors() {
            if expected != 200 {
                let refused = use_case.handle(&actor, request(&scene, &second)).await;
                assert_eq!(status(refused), expected);
            }
        }
        for (payment, next, left) in [
            (&second, date!(2026 - 01 - 10), 1),
            (&first, date!(2025 - 12 - 10), 0),
        ] {
            let undone = use_case
                .handle(&scene.owner, request(&scene, payment))
                .await;
            assert_eq!(undone.unwrap().data.next_due_date, Some(next));
            assert_eq!(scene.entries.entries().len(), left);
        }
        let again = use_case.handle(&scene.owner, request(&scene, &first)).await;
        assert_eq!(status(again), 404);
        assert!(scene.charges.charges()[0].data() == charge.data());
    }

    #[tokio::test]
    async fn an_expense_in_a_paid_invoice_stays_until_the_invoice_is_undone() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            payment_method: PaymentMethod::CreditCard,
            card_id: Some(scene.catalog.card),
            ..scene.data()
        });
        scene.pay(charge.id(), date!(2026 - 02 - 10)).await.unwrap();
        let entry = scene.entries.entries().remove(0);
        let settled = EntryData {
            status: EntryStatus::Settled,
            invoice_payment_id: Some(Uuid::now_v7()),
            ..entry.data().clone()
        };
        let after = entry.changed(&scene.catalog.book, 1, settled).unwrap();
        let batch = EntryBatch::new(&scene.owner).update(entry, after);
        scene.entries.save(&batch).await.unwrap();

        let payment = last(&scene, charge.id()).await;
        let refused = UndoChargePaymentUseCase::new(scene.desk.clone())
            .handle(&scene.owner, request(&scene, &payment))
            .await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        assert_eq!(scene.entries.entries().len(), 1);
    }

    #[tokio::test]
    async fn a_paired_expense_stays_until_the_pair_is_undone() {
        let scene = Scene::new();
        let charge = scene.store(scene.data());
        scene.pay(charge.id(), date!(2026 - 02 - 10)).await.unwrap();
        let entry = scene.entries.entries().remove(0);
        let paired = EntryData {
            transfer_id: Some(Uuid::now_v7()),
            ..entry.data().clone()
        };
        let after = entry.changed(&scene.catalog.book, 1, paired).unwrap();
        let batch = EntryBatch::new(&scene.owner).update(entry, after);
        scene.entries.save(&batch).await.unwrap();
        let before = scene.charges.charges();

        let payment = last(&scene, charge.id()).await;
        let refused = UndoChargePaymentUseCase::new(scene.desk.clone())
            .handle(&scene.owner, request(&scene, &payment))
            .await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        assert_eq!(scene.entries.entries().len(), 1);
        assert!(scene.charges.charges() == before);
    }

    #[tokio::test]
    async fn a_wrong_payment_of_an_ended_charge_can_still_be_undone() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            paid_until: Some(date!(2025 - 11 - 10)),
            ..scene.data()
        });
        scene.pay(charge.id(), date!(2025 - 12 - 10)).await.unwrap();
        let paid = scene.charges.charges().remove(0);
        let ended = paid.changed(ChargeData {
            ended_on: Some(TODAY),
            ..paid.data().clone()
        });
        scene
            .desk
            .save(&scene.owner, paid, ended.unwrap(), None)
            .await
            .unwrap();
        let payment = last(&scene, charge.id()).await;
        let undone = UndoChargePaymentUseCase::new(scene.desk.clone())
            .handle(&scene.owner, request(&scene, &payment))
            .await
            .unwrap();
        assert_eq!(undone.data.late_count, 2);
        assert_eq!(undone.data.charge.data().ended_on, Some(TODAY));
    }
}
