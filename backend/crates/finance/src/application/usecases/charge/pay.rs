use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails, ensure_not_ended, ensure_unpaired, leaving};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::PaymentChange;
use crate::enterprise::entities::RecurringCharge;
use crate::enterprise::value_objects::{Amount, EntryOrigin, Month};

pub struct PayChargeRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub due_date: Date,
    pub date: Date,
    pub amount: Amount,
    pub version: Option<i32>,
    pub action_id: Option<Uuid>,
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
        actor.require_change()?;
        let action = request
            .action_id
            .map(|id| Action::new(actor, "charge.pay", id));
        let (before, is_recorded) = self.read(actor, &request, action.as_ref()).await?;
        if is_recorded {
            return self.answer(request.today, before).await;
        }
        let is_seen = request
            .version
            .is_none_or(|version| version == before.version());
        if request.due_date != before.data().next_due_date() || !is_seen {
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
        let mut waiting = self.desk.waiting(&before).await?;
        let month = Month::of(request.due_date);
        let of_this_due_date = waiting
            .iter()
            .position(|entry| Month::of(entry.data().date) == month)
            .map(|index| waiting.remove(index));
        let batch = EntryBatch::new(actor);
        let (after, payment, batch) = match of_this_due_date {
            Some(entry) => {
                ensure_unpaired(&entry)?;
                let (after, payment, settled) =
                    before.paid_with(&catalog, &entry, request.date, request.amount)?;
                (after, payment, batch.update(entry, settled))
            }
            None => {
                let (after, payment, entry) =
                    before.paid(&catalog, request.date, request.amount)?;
                (after, payment, batch.create([entry]))
            }
        };
        waiting.retain(|entry| after.data().is_past(entry));
        let batch = leaving(batch, waiting)?;
        let payment = Some((PaymentChange::Recorded(payment, action.clone()), batch));
        let saved = self.desk.save(actor, before, after.clone(), payment).await;
        if matches!(saved, Err(UseCaseError::Conflict(_))) {
            // Another one was saved at the same time: this same payment, or one of the same due date.
            let (now, is_recorded) = self.read(actor, &request, action.as_ref()).await?;
            if is_recorded {
                return self.answer(request.today, now).await;
            }
        }
        saved?;
        self.answer(request.today, after).await
    }

    /// The charge of now, and whether this same payment is already in it. Refuses what can no longer be paid.
    async fn read(
        &self,
        actor: &Actor,
        request: &PayChargeRequest,
        action: Option<&Action>,
    ) -> Result<(RecurringCharge, bool), UseCaseError> {
        let find = || self.desk.find(actor, request.book_id, request.id);
        let charge = find().await?;
        if let Some(action) = action
            && let Some(entry_id) = self.desk.charge_repository.registered_by(action).await?
        {
            let entries = self
                .desk
                .entry_repository
                .find(actor.workspace_id(), charge.book_id(), &[entry_id])
                .await?;
            let origin = EntryOrigin::Charge(charge.id());
            if entries.iter().any(|entry| entry.data().origin == origin) {
                // Read again: it may have been recorded after the reading above.
                return Ok((find().await?, true));
            }
            return Err(UseCaseError::Conflict("charge payment".into()));
        }
        ensure_not_ended(&charge)?;
        if charge.data().paid_until >= Some(request.due_date) {
            return Err(UseCaseError::Refused(
                "Este vencimento já foi pago. Confira os últimos pagamentos.".into(),
            ));
        }
        Ok((charge, false))
    }

    async fn answer(
        &self,
        today: Date,
        charge: RecurringCharge,
    ) -> Result<PayChargeResponse, UseCaseError> {
        Ok(PayChargeResponse {
            data: self.desk.details_of(today, charge).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, field, status};
    use crate::application::usecases::charge::undo_payment::{
        UndoChargePaymentRequest, UndoChargePaymentUseCase,
    };
    use crate::enterprise::entities::ChargeData;
    use crate::enterprise::value_objects::{EntryGroup, EntryStatus, PaymentMethod};
    use crate::test_support::{cents, monthly};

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
            date,
            ..scene.payment(charge.id(), date!(2026 - 02 - 10))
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
            let request = scene.payment(charge.id(), date!(2026 - 02 - 10));
            let use_case = PayChargeUseCase::new(scene.desk.clone());
            assert_eq!(status(use_case.handle(&actor, request).await), expected);
            assert_eq!(scene.entries.entries().len(), usize::from(expected == 200));
        }
    }

    const DUE: Date = date!(2026 - 02 - 10);

    #[tokio::test]
    async fn a_charge_changed_since_it_was_seen_is_not_paid() {
        let scene = Scene::new();
        let seen = scene.store(scene.data());
        let use_case = PayChargeUseCase::new(scene.desk.clone());
        let request = |version| PayChargeRequest {
            version: Some(version),
            ..scene.payment(seen.id(), DUE)
        };
        let changed = seen.changed(ChargeData {
            amount: cents(20_000),
            payment_method: PaymentMethod::CreditCard,
            card_id: Some(scene.catalog.card),
            ..seen.data().clone()
        });
        let changed = changed.unwrap();
        scene
            .desk
            .save(&scene.owner, seen.clone(), changed.clone(), None)
            .await
            .unwrap();
        let refused = use_case.handle(&scene.owner, request(seen.version())).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert!(scene.entries.entries().is_empty());
        let paid = use_case.handle(&scene.owner, request(changed.version()));
        assert_eq!(status(paid.await), 200);
        assert_eq!(scene.entries.entries().len(), 1);
    }

    #[tokio::test]
    async fn another_due_day_without_a_payment_is_a_change_and_not_already_paid() {
        let scene = Scene::new();
        let paid_until = Some(date!(2026 - 01 - 10));
        let seen = scene.store(ChargeData {
            paid_until,
            ..scene.data()
        });
        assert_eq!(seen.data().next_due_date(), DUE);
        let changed = seen.changed(ChargeData {
            schedule: monthly(20, 5),
            ..seen.data().clone()
        });
        let changed = changed.unwrap();
        assert!(changed.data().next_due_date() < DUE);
        scene
            .desk
            .save(&scene.owner, seen.clone(), changed, None)
            .await
            .unwrap();
        let refused = scene.pay(seen.id(), DUE).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert!(scene.entries.entries().is_empty());
    }

    #[tokio::test]
    async fn the_same_payment_again_answers_with_the_charge_of_now() {
        let scene = Scene::new();
        let seen = scene.store(scene.data());
        let action_id = Some(Uuid::now_v7());
        let use_case = PayChargeUseCase::new(scene.desk.clone());
        let again = async || {
            let request = PayChargeRequest {
                version: Some(seen.version()),
                action_id,
                ..scene.payment(seen.id(), DUE)
            };
            let sent = use_case.handle(&scene.owner, request).await;
            sent.map(|response| response.data)
        };
        let first = again().await.unwrap();
        assert_eq!(again().await.unwrap(), first);

        let renamed = first.charge.changed(ChargeData {
            name: "Outro nome".into(),
            ended_on: Some(TODAY),
            ..first.charge.data().clone()
        });
        let renamed = renamed.unwrap();
        scene
            .desk
            .save(&scene.owner, first.charge, renamed.clone(), None)
            .await
            .unwrap();
        assert_eq!(again().await.unwrap().charge, renamed);
        assert_eq!(scene.entries.entries().len(), 1);

        let other = scene.store(scene.data());
        let elsewhere = PayChargeRequest {
            action_id,
            ..scene.payment(other.id(), DUE)
        };
        let refused = use_case.handle(&scene.owner, elsewhere).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert_eq!(scene.entries.entries().len(), 1);
    }

    #[tokio::test]
    async fn a_payment_that_was_undone_is_not_recorded_by_its_repetition() {
        let scene = Scene::new();
        let charge = scene.store(scene.data());
        let action_id = Some(Uuid::now_v7());
        let use_case = PayChargeUseCase::new(scene.desk.clone());
        let request = || PayChargeRequest {
            action_id,
            ..scene.payment(charge.id(), DUE)
        };
        use_case.handle(&scene.owner, request()).await.unwrap();
        let (workspace_id, book_id) = (scene.owner.workspace_id(), scene.book_id());
        let last =
            scene
                .desk
                .charge_repository
                .last_payments(workspace_id, book_id, charge.id(), 1);
        let undo = UndoChargePaymentRequest {
            book_id,
            id: charge.id(),
            payment_id: last.await.unwrap()[0].id,
            today: TODAY,
        };
        let undone = UndoChargePaymentUseCase::new(scene.desk.clone());
        undone.handle(&scene.owner, undo).await.unwrap();
        let refused = use_case.handle(&scene.owner, request()).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert!(scene.entries.entries().is_empty());
    }
}
