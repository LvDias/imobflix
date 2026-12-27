use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, owner_of};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{ChargeChange, PaymentChange};
use crate::enterprise::entities::RecurringCharge;
use crate::enterprise::value_objects::Month;

pub struct EnterChargesRequest {
    pub workspace_id: Uuid,
    pub today: Date,
}

/// What the routine does on the due day of a marked charge. Nobody did it, so it has no audit.
pub struct EnterChargesUseCase {
    desk: ChargeDesk,
}

impl EnterChargesUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn workspaces(&self, today: Date) -> Result<Vec<Uuid>, UseCaseError> {
        self.desk
            .charge_repository
            .workspaces_with_entering(today)
            .await
    }

    pub async fn handle(&self, request: EnterChargesRequest) -> Result<(), UseCaseError> {
        let EnterChargesRequest {
            workspace_id,
            today,
        } = request;
        let people = self.desk.people(workspace_id).await?;
        let Some(owner) = owner_of(&people) else {
            return Ok(());
        };
        let book_ids: Vec<Uuid> = owner.book_ids.iter().copied().collect();
        let charges = self
            .desk
            .charge_repository
            .list(workspace_id, &book_ids)
            .await?;
        for charge in charges {
            let Some(due_date) = charge.data().due_to_enter(today) else {
                continue;
            };
            let id = charge.id();
            if let Err(error) = self.enter(charge, due_date).await {
                tracing::warn!(%id, %error, "charge did not enter its book, will retry");
            }
        }
        Ok(())
    }

    async fn enter(&self, charge: RecurringCharge, due_date: Date) -> Result<(), UseCaseError> {
        let (workspace_id, book_id) = (charge.workspace_id(), charge.book_id());
        let repository = &self.desk.charge_repository;
        let is_paid = repository
            .last_payments(workspace_id, book_id, charge.id(), 1)
            .await?
            .iter()
            .any(|payment| Month::of(payment.due_date) >= Month::of(due_date));
        if is_paid || repository.has_equal_expense(&charge, due_date).await? {
            return Ok(());
        }
        let catalog = self
            .desk
            .entry_repository
            .catalog(workspace_id, book_id)
            .await?;
        if charge.data().check_references(&catalog).is_err() {
            return Ok(());
        }
        let (after, payment, entry) = charge.entered(&catalog, due_date)?;
        let payment = match payment {
            Some(payment) => PaymentChange::Recorded(payment, None),
            None => PaymentChange::Waiting,
        };
        let batch = EntryBatch::from_event(workspace_id).create([entry]);
        let change = ChargeChange {
            before: charge,
            after,
            payment: Some((payment, batch)),
            event: None,
        };
        match repository.save(&change).await {
            Err(UseCaseError::Conflict(_)) => Ok(()),
            saved => saved,
        }
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::date;

    use super::*;
    use crate::application::ports::FinanceMember;
    use crate::application::repositories::traits::EntryRepository;
    use crate::application::usecases::charge::end::{EndChargeRequest, EndChargeUseCase};
    use crate::application::usecases::charge::pay::{PayChargeRequest, PayChargeUseCase};
    use crate::application::usecases::charge::scene::{Scene, fields};
    use crate::application::usecases::charge::set_active::{
        SetChargeActiveRequest, SetChargeActiveUseCase,
    };
    use crate::application::usecases::charge::undo_payment::{
        UndoChargePaymentRequest, UndoChargePaymentUseCase,
    };
    use crate::application::usecases::charge::update::{UpdateChargeRequest, UpdateChargeUseCase};
    use crate::application::usecases::charge::{ChargeDetails, ChargeFields};
    use crate::enterprise::entities::{ChargeData, ChargeStatus, Entry, EntryData};
    use crate::enterprise::value_objects::{
        BillingDay, ChargeSchedule, EntryGroup, EntryOrigin, EntryStatus, Frequency, PaymentMethod,
    };
    use crate::test_support::{cents, monthly};

    const DUE: Date = date!(2026 - 02 - 10);
    const NEXT: Date = date!(2026 - 03 - 10);

    fn marked(scene: &Scene) -> ChargeData {
        ChargeData {
            enters_on_due: true,
            enters_from: Some(date!(2026 - 01 - 15)),
            paid_until: Some(date!(2026 - 01 - 10)),
            ..scene.data()
        }
    }

    async fn run(scene: &Scene, today: Date) {
        let request = EnterChargesRequest {
            workspace_id: scene.owner.workspace_id(),
            today,
        };
        let use_case = EnterChargesUseCase::new(scene.desk.clone());
        use_case.handle(request).await.unwrap();
    }

    fn dates(scene: &Scene) -> Vec<Date> {
        let entries = scene.entries.entries();
        entries.iter().map(|entry| entry.data().date).collect()
    }

    async fn update(
        scene: &Scene,
        today: Date,
        change: ChargeData,
        enters_on_due: Option<bool>,
    ) -> Result<ChargeDetails, UseCaseError> {
        let charge = scene.charges.charges().remove(0);
        let request = UpdateChargeRequest {
            book_id: charge.book_id(),
            id: charge.id(),
            version: charge.version(),
            today,
            fields: ChargeFields {
                enters_on_due,
                ..fields(change)
            },
        };
        let use_case = UpdateChargeUseCase::new(scene.desk.clone());
        let changed = use_case.handle(&scene.owner, request).await?;
        Ok(changed.data)
    }

    async fn pay(scene: &Scene, today: Date) -> Result<ChargeDetails, UseCaseError> {
        let charge = scene.charges.charges().remove(0);
        let request = PayChargeRequest {
            date: today,
            amount: cents(16_000),
            ..scene.payment(charge.id(), charge.data().next_due_date())
        };
        let use_case = PayChargeUseCase::new(scene.desk.clone());
        let paid = use_case.handle(&scene.owner, request).await?;
        Ok(paid.data)
    }

    async fn undo(scene: &Scene, id: Uuid, today: Date) {
        let (workspace_id, book_id) = (scene.owner.workspace_id(), scene.book_id());
        let repository = &scene.desk.charge_repository;
        let last = repository.last_payments(workspace_id, book_id, id, 1).await;
        let request = UndoChargePaymentRequest {
            book_id,
            id,
            payment_id: last.unwrap()[0].id,
            today,
        };
        let use_case = UndoChargePaymentUseCase::new(scene.desk.clone());
        use_case.handle(&scene.owner, request).await.unwrap();
    }

    #[tokio::test]
    async fn on_the_due_day_the_expense_waits_in_the_book_once_and_the_charge_stays_unpaid() {
        let scene = Scene::new();
        let charge = scene.store(marked(&scene));
        run(&scene, date!(2026 - 02 - 09)).await;
        assert!(scene.entries.entries().is_empty());
        for _ in 0..3 {
            run(&scene, DUE).await;
        }
        let entries = scene.entries.entries();
        assert_eq!(entries.len(), 1);
        let entry = entries[0].data();
        assert_eq!((entry.date, entry.amount.cents()), (DUE, 15_000));
        assert_eq!(entry.status, EntryStatus::Pending);
        assert_eq!(entry.origin, EntryOrigin::Charge(charge.id()));
        assert!(scene.entries.events().is_empty() && scene.charges.events().is_empty());

        let late = scene.charges.charges().remove(0);
        assert_eq!(late.data().next_due_date(), DUE);
        let day_after = DUE + Duration::DAY;
        assert_eq!(late.data().status(day_after), ChargeStatus::Late);
        assert!(late.data().gives_notice(day_after));
        let shown = scene.desk.details_of(day_after, late).await.unwrap();
        assert_eq!(shown.waiting, [DUE]);

        run(&scene, NEXT).await;
        assert_eq!(dates(&scene), [DUE, NEXT]);
    }

    #[tokio::test]
    async fn an_unmarked_a_deactivated_and_an_ended_charge_enter_nothing() {
        let scene = Scene::new();
        let data = marked(&scene);
        for data in [
            ChargeData {
                enters_on_due: false,
                ..data.clone()
            },
            ChargeData {
                is_active: false,
                ..data.clone()
            },
            ChargeData {
                ended_on: Some(DUE),
                ..data
            },
        ] {
            scene.store(data);
        }
        run(&scene, DUE).await;
        assert!(scene.entries.entries().is_empty());
    }

    #[tokio::test]
    async fn no_month_from_before_the_marking_enters_and_a_stopped_server_makes_up_for_a_week() {
        let marking = date!(2026 - 02 - 11);
        for (enters_from, today, expected) in [
            (marking, marking, 0),
            (DUE, DUE, 1),
            (DUE, DUE + Duration::days(7), 1),
            (DUE, DUE + Duration::days(8), 0),
        ] {
            let scene = Scene::new();
            scene.store(ChargeData {
                enters_from: Some(enters_from),
                ..marked(&scene)
            });
            run(&scene, today).await;
            assert_eq!(scene.entries.entries().len(), expected, "{today}");
        }
    }

    #[tokio::test]
    async fn a_month_already_registered_does_not_enter() {
        let scene = Scene::new();
        let charge = scene.store(marked(&scene));
        scene.pay(charge.id(), DUE).await.unwrap();
        let later_day = ChargeData {
            schedule: monthly(20, 5),
            ..scene.charges.charges()[0].data().clone()
        };
        update(&scene, DUE, later_day, None).await.unwrap();
        run(&scene, date!(2026 - 02 - 20)).await;
        assert_eq!(scene.entries.entries().len(), 1);

        for (date, amount, is_the_same) in [
            (date!(2026 - 01 - 31), 15_000, true),
            (date!(2026 - 02 - 28), 15_000, true),
            (date!(2026 - 01 - 30), 15_000, false),
            (DUE, 15_001, false),
        ] {
            let scene = Scene::new();
            scene.store(marked(&scene));
            let data = EntryData {
                date,
                amount: cents(amount),
                ..scene.catalog.entry(EntryGroup::Expense)
            };
            let entry = Entry::new(&scene.catalog.book, data).unwrap();
            let batch = EntryBatch::new(&scene.owner).create([entry]);
            scene.entries.save(&batch).await.unwrap();
            run(&scene, DUE).await;
            let expected = if is_the_same { 1 } else { 2 };
            assert_eq!(scene.entries.entries().len(), expected, "{date} {amount}");
        }
    }

    #[tokio::test]
    async fn on_a_card_the_charge_moves_on_unless_an_older_month_is_open() {
        for (paid_until, expected) in [(date!(2026 - 01 - 10), 1), (date!(2025 - 12 - 10), 0)] {
            let scene = Scene::new();
            scene.store(ChargeData {
                payment_method: PaymentMethod::CreditCard,
                card_id: Some(scene.catalog.card),
                paid_until: Some(paid_until),
                ..marked(&scene)
            });
            run(&scene, DUE).await;
            let entries = scene.entries.entries();
            assert_eq!(entries.len(), expected);
            let charge = scene.charges.charges().remove(0);
            if expected == 1 {
                assert_eq!(entries[0].data().status, EntryStatus::Pending);
                assert_eq!(charge.data().paid_until, Some(DUE));
                let shown = scene.desk.details_of(DUE, charge).await.unwrap();
                assert!(shown.waiting.is_empty());
            } else {
                assert_eq!(charge.data().paid_until, Some(paid_until));
            }
        }
    }

    #[tokio::test]
    async fn a_removed_category_or_an_account_without_an_owner_enters_nothing() {
        let scene = Scene::new();
        let charge = scene.store(marked(&scene));
        let mut emptied = scene.catalog.book.clone();
        emptied.categories.clear();
        scene.entries.set_catalog(emptied);
        run(&scene, DUE).await;
        scene.entries.set_catalog(scene.catalog.book.clone());
        let workspace_id = scene.owner.workspace_id();
        let closed = FinanceMember {
            is_person_removed: true,
            ..scene.titular.clone()
        };
        scene.members.set(workspace_id, vec![closed]);
        run(&scene, DUE).await;
        assert!(scene.entries.entries().is_empty());
        assert_eq!(scene.charges.charges(), [charge]);

        // Who left was in charge of it: the book is of the account.
        scene.members.set(workspace_id, vec![scene.titular.clone()]);
        run(&scene, DUE).await;
        assert_eq!(scene.entries.entries().len(), 1);
    }

    #[tokio::test]
    async fn the_payment_settles_the_same_expense_and_undone_it_does_not_enter_again() {
        let scene = Scene::new();
        let charge = scene.store(marked(&scene));
        run(&scene, DUE).await;
        let waiting = scene.entries.entries().remove(0);
        let paid_on = date!(2026 - 02 - 12);
        let paid = pay(&scene, paid_on).await.unwrap();
        assert_eq!(paid.next_due_date, Some(NEXT));
        assert!(paid.waiting.is_empty());
        let entries = scene.entries.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id(), waiting.id());
        let settled = entries[0].data();
        assert_eq!((settled.date, settled.amount.cents()), (paid_on, 16_000));
        assert_eq!(settled.status, EntryStatus::Settled);
        assert_eq!(scene.entries.events().len(), 1);

        undo(&scene, charge.id(), paid_on).await;
        run(&scene, paid_on).await;
        assert!(scene.entries.entries().is_empty());
        pay(&scene, paid_on).await.unwrap();
        assert_eq!(scene.entries.entries().len(), 1);
    }

    #[tokio::test]
    async fn an_early_payment_undone_enters_on_the_due_day_only_if_it_did_not_come_yet() {
        for on_card in [false, true] {
            for (undone_on, today, expected) in [
                (date!(2026 - 02 - 09), DUE, 1),
                (DUE, DUE, 0),
                (date!(2026 - 02 - 12), date!(2026 - 02 - 12), 0),
            ] {
                let scene = Scene::new();
                let mut data = marked(&scene);
                if on_card {
                    data.payment_method = PaymentMethod::CreditCard;
                    data.card_id = Some(scene.catalog.card);
                }
                let charge = scene.store(data);
                pay(&scene, date!(2026 - 02 - 08)).await.unwrap();
                undo(&scene, charge.id(), undone_on).await;
                run(&scene, today).await;
                let context = format!("{on_card} {undone_on}");
                assert_eq!(scene.entries.entries().len(), expected, "{context}");
                let next = scene.charges.charges()[0].data().next_due_date();
                let has_moved_on = on_card && expected == 1;
                assert_eq!(next, if has_moved_on { NEXT } else { DUE }, "{context}");

                run(&scene, NEXT).await;
                let of_march = dates(&scene).contains(&NEXT);
                assert_eq!(of_march, !on_card || has_moved_on, "{context}");
            }
        }
    }

    #[tokio::test]
    async fn new_dates_alone_never_take_out_what_waits() {
        let today = date!(2026 - 02 - 12);
        let without_paid_until = |scene: &Scene| ChargeData {
            starts_on: date!(2026 - 02 - 08),
            enters_from: Some(date!(2026 - 02 - 08)),
            paid_until: None,
            ..marked(scene)
        };
        let scene = Scene::new();
        scene.store(without_paid_until(&scene));
        run(&scene, DUE).await;
        let earlier = ChargeData {
            schedule: monthly(5, 1),
            ..scene.charges.charges()[0].data().clone()
        };
        let changed = update(&scene, today, earlier, None).await.unwrap();
        assert_eq!(changed.next_due_date, Some(date!(2026 - 02 - 05)));
        assert_eq!(changed.waiting, [DUE]);
        pay(&scene, today).await.unwrap();
        assert_eq!(scene.entries.entries().len(), 1);

        let day = |day| BillingDay::new("due_day", day).unwrap();
        let yearly = ChargeSchedule::new(Frequency::Yearly, Some(6), day(10), day(5)).unwrap();
        for (paid_until, schedule) in [
            (None, yearly),
            (Some(date!(2026 - 01 - 10)), yearly),
            (Some(date!(2026 - 02 - 08)), monthly(5, 1)),
        ] {
            let scene = Scene::new();
            scene.store(ChargeData {
                paid_until,
                ..without_paid_until(&scene)
            });
            run(&scene, DUE).await;
            let data = ChargeData {
                schedule,
                ..scene.charges.charges()[0].data().clone()
            };
            let before = scene.charges.charges();
            let refused = update(&scene, today, data.clone(), None).await;
            assert!(
                matches!(refused, Err(UseCaseError::Refused(_))),
                "{paid_until:?}"
            );
            assert_eq!(scene.charges.charges(), before);
            assert_eq!(dates(&scene), [DUE]);

            let told = ChargeData {
                paid_until: Some(DUE),
                ..data
            };
            update(&scene, today, told, None).await.unwrap();
            assert!(scene.entries.entries().is_empty());
        }
    }

    #[tokio::test]
    async fn paid_until_past_the_month_takes_its_expense_out_and_another_change_does_not() {
        let scene = Scene::new();
        scene.store(marked(&scene));
        run(&scene, DUE).await;
        let data = || scene.charges.charges()[0].data().clone();
        let changed = ChargeData {
            amount: cents(99),
            schedule: monthly(20, 5),
            ..data()
        };
        update(&scene, DUE, changed, None).await.unwrap();
        run(&scene, date!(2026 - 02 - 20)).await;
        let entries = scene.entries.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].data().amount.cents(), 15_000);

        let paid = ChargeData {
            paid_until: Some(date!(2026 - 02 - 20)),
            ..data()
        };
        let paid = update(&scene, date!(2026 - 02 - 20), paid, None).await;
        assert!(paid.unwrap().waiting.is_empty());
        assert!(scene.entries.entries().is_empty());
        assert_eq!(scene.entries.events().len(), 1);
    }

    #[tokio::test]
    async fn marking_again_or_reactivating_brings_no_month_back() {
        let scene = Scene::new();
        scene.store(marked(&scene));
        run(&scene, DUE).await;
        let data = || scene.charges.charges()[0].data().clone();
        let off = update(&scene, DUE, data(), Some(false)).await.unwrap();
        assert!(!off.charge.data().enters_on_due);
        let on = update(&scene, DUE, data(), Some(true)).await.unwrap();
        assert_eq!(on.charge.data().enters_from, Some(date!(2026 - 03 - 01)));
        run(&scene, DUE).await;
        assert_eq!(dates(&scene), [DUE]);

        let later = date!(2026 - 03 - 12);
        for (is_active, today) in [(false, DUE), (true, later)] {
            let charge = scene.charges.charges().remove(0);
            let request = SetChargeActiveRequest {
                book_id: charge.book_id(),
                id: charge.id(),
                version: charge.version(),
                is_active,
                today,
            };
            let use_case = SetChargeActiveUseCase::new(scene.desk.clone());
            use_case.handle(&scene.owner, request).await.unwrap();
        }
        run(&scene, later).await;
        assert_eq!(dates(&scene), [DUE]);
        run(&scene, date!(2026 - 04 - 10)).await;
        assert_eq!(dates(&scene), [DUE, date!(2026 - 04 - 10)]);
    }

    #[tokio::test]
    async fn ending_takes_out_what_waits_unless_it_is_paired() {
        for is_paired in [false, true] {
            let scene = Scene::new();
            scene.store(marked(&scene));
            run(&scene, DUE).await;
            run(&scene, NEXT).await;
            if is_paired {
                let entry = scene.entries.entries().remove(0);
                let data = EntryData {
                    transfer_id: Some(Uuid::now_v7()),
                    ..entry.data().clone()
                };
                let after = entry.changed(&scene.catalog.book, 1, data).unwrap();
                let batch = EntryBatch::new(&scene.owner).update(entry, after);
                scene.entries.save(&batch).await.unwrap();
                let refused = pay(&scene, NEXT).await;
                assert!(matches!(refused, Err(UseCaseError::Refused(_))));
            }
            let charge = scene.charges.charges().remove(0);
            let request = EndChargeRequest {
                book_id: charge.book_id(),
                id: charge.id(),
                version: charge.version(),
                today: NEXT,
            };
            let ended = EndChargeUseCase::new(scene.desk.clone())
                .handle(&scene.owner, request)
                .await;
            assert_eq!(ended.is_err(), is_paired);
            let left = scene.entries.entries().len();
            assert_eq!(left, if is_paired { 2 } else { 0 });
        }
    }
}
