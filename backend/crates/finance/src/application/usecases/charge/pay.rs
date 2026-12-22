use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails, ensure_not_ended};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::PaymentChange;
use crate::enterprise::value_objects::Amount;

pub struct PayChargeRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub due_date: Date,
    pub date: Date,
    pub amount: Amount,
    pub today: Date,
}

pub struct PayChargeResponse {
    pub data: ChargeDetails,
}

pub struct PayChargeUseCase {
    desk: ChargeDesk,
}

impl PayChargeUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PayChargeRequest,
    ) -> Result<PayChargeResponse, UseCaseError> {
        let before = self.desk.find(actor, request.book_id, request.id).await?;
        ensure_not_ended(&before)?;
        let next_due_date = before.data().next_due_date();
        if request.due_date < next_due_date {
            return Err(UseCaseError::Refused(
                "Este vencimento já foi pago. Confira os últimos pagamentos.".into(),
            ));
        }
        if request.due_date > next_due_date {
            return Err(UseCaseError::Conflict("charge".into()));
        }
        let catalog = self
            .desk
            .entry_repository
            .catalog(actor.workspace_id(), before.book_id())
            .await?;
        before.data().check_references(&catalog).map_err(|_| {
            UseCaseError::Refused(
                "A categoria, a subcategoria ou o cartão desta cobrança foi excluído. \
                 Edite a cobrança antes de registrar o pagamento."
                    .into(),
            )
        })?;
        let (after, payment, entry) = before.paid(&catalog, request.date, request.amount)?;
        let batch = EntryBatch::new(actor).create([entry]);
        let payment = Some((PaymentChange::Recorded(payment), batch));
        self.desk
            .save(actor, before, after.clone(), payment)
            .await?;
        Ok(PayChargeResponse {
            data: self.desk.details_of(request.today, after).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, field, status};
    use crate::enterprise::entities::ChargeData;
    use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus, PaymentMethod};
    use crate::test_support::cents;

    #[tokio::test]
    async fn a_payment_creates_the_expense_and_pays_the_oldest_cycle_once() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            paid_until: Some(date!(2025 - 11 - 10)),
            ..scene.data()
        });
        let paid = scene.pay(charge.id(), date!(2025 - 12 - 10)).await.unwrap();
        assert_eq!(paid.next_due_date, Some(date!(2026 - 01 - 10)));
        assert_eq!(paid.late_count, 1);
        let entries = scene.entries.entries();
        let entry = entries[0].data();
        assert_eq!(entries[0].group(), EntryGroup::Expense);
        assert_eq!((entry.date, entry.amount.cents()), (TODAY, 15_000));
        assert_eq!(entry.status, EntryStatus::Settled);
        assert_eq!(entry.description, "Cobrança inventada");
        assert_eq!(entry.origin, EntryOrigin::Charge(charge.id()));

        let again = scene.pay(charge.id(), date!(2025 - 12 - 10)).await;
        assert!(matches!(again, Err(UseCaseError::Refused(_))));
        let ahead = scene.pay(charge.id(), date!(2026 - 02 - 10)).await;
        assert!(matches!(ahead, Err(UseCaseError::Conflict(_))));
        assert_eq!(scene.entries.entries().len(), 1);
    }

    #[tokio::test]
    async fn on_a_credit_card_the_expense_waits_for_the_invoice() {
        let scene = Scene::new();
        let charge = scene.store(ChargeData {
            payment_method: PaymentMethod::CreditCard,
            card_id: Some(scene.catalog.card),
            ..scene.data()
        });
        scene.pay(charge.id(), date!(2026 - 02 - 10)).await.unwrap();
        let entries = scene.entries.entries();
        assert_eq!(entries[0].data().status, EntryStatus::Pending);
        assert_eq!(entries[0].data().card_id, Some(scene.catalog.card));
    }

    #[tokio::test]
    async fn nothing_is_paid_with_a_removed_category_or_an_invalid_date() {
        let scene = Scene::new();
        let charge = scene.store(scene.data());
        let use_case = PayChargeUseCase::new(scene.desk.clone());
        let request = |date| PayChargeRequest {
            book_id: scene.book_id(),
            id: charge.id(),
            due_date: date!(2026 - 02 - 10),
            date,
            amount: cents(1),
            today: TODAY,
        };
        let invalid = request(date!(1800 - 01 - 01));
        let refused = use_case.handle(&scene.owner, invalid).await;
        assert_eq!(field(refused).as_deref(), Some("date"));
        let mut emptied = scene.catalog.book.clone();
        emptied.categories.clear();
        scene.entries.set_catalog(emptied);
        let refused = use_case.handle(&scene.owner, request(TODAY)).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        assert!(scene.entries.entries().is_empty());
        assert_eq!(scene.charges.charges(), [charge]);
    }

    #[tokio::test]
    async fn only_who_opens_the_book_pays() {
        for index in 0..3 {
            let scene = Scene::new();
            let charge = scene.store(scene.data());
            let (actor, expected) = scene.visitors().swap_remove(index);
            let request = PayChargeRequest {
                book_id: scene.book_id(),
                id: charge.id(),
                due_date: date!(2026 - 02 - 10),
                date: TODAY,
                amount: cents(1),
                today: TODAY,
            };
            let use_case = PayChargeUseCase::new(scene.desk.clone());
            assert_eq!(status(use_case.handle(&actor, request).await), expected);
            assert_eq!(scene.entries.entries().len(), usize::from(expected == 200));
        }
    }
}
