use std::sync::Arc;

use shared_kernel::Actor;
use time::macros::{date, datetime};
use time::{Date, Duration};

use super::*;
use crate::application::audit::{self, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::{FinanceMember, InMemoryFinanceMembers};
use crate::application::repositories::traits::EntryRepository;
use crate::application::usecases::charge::end::{EndChargeRequest, EndChargeUseCase};
use crate::application::usecases::charge::list::{ListChargesRequest, ListChargesUseCase};
use crate::application::usecases::charge::list_notices::{
    ListChargeNoticesRequest, ListChargeNoticesUseCase,
};
use crate::context::FinanceContext;
use crate::enterprise::entities::EntryData;
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus};
use crate::infra::database::PostgresEntryRepository;
use crate::infra::database::uses::{BOOK_USES, CATEGORY_USES, is_used};
use crate::test_support::fictional_year::{FictionalYear, TODAY, expected_table, reais};
use crate::test_support::{Catalog, cents, charge_data, member, migrated, owner};

struct Stored {
    repository: PostgresChargeRepository,
    actor: Actor,
    catalog: Catalog,
    charge: RecurringCharge,
}

async fn stored(pool: &PgPool, change: impl Fn(&Catalog, ChargeData) -> ChargeData) -> Stored {
    migrated(pool).await;
    let actor = owner(Uuid::now_v7());
    let catalog = Catalog::stored(pool, actor.workspace_id()).await;
    let data = change(&catalog, charge_data(&catalog));
    let charge = RecurringCharge::new(actor.workspace_id(), catalog.book.book_id, data).unwrap();
    let stored = Stored {
        repository: PostgresChargeRepository::new(pool.clone()),
        actor,
        catalog,
        charge,
    };
    stored.create(&stored.charge).await.unwrap();
    stored
}

impl Stored {
    async fn create(&self, charge: &RecurringCharge) -> Result<Uuid, UseCaseError> {
        let action = Action::new(&self.actor, "charge.register", Uuid::now_v7());
        let entity = FinanceEntity::RecurringCharge;
        let event = audit::created(&self.actor, entity, charge.id(), vec![]).unwrap();
        self.repository.create(charge, &action, &event).await
    }

    fn change(&self, before: &RecurringCharge, after: RecurringCharge) -> ChargeChange {
        let entity = FinanceEntity::RecurringCharge;
        ChargeChange {
            event: audit::updated(&self.actor, entity, before.id(), vec![], vec![]).ok(),
            before: before.clone(),
            after,
            payment: None,
        }
    }

    fn payment(&self, before: &RecurringCharge) -> ChargeChange {
        let paid = before.paid(&self.catalog.book, TODAY, cents(700));
        let (after, payment, entry) = paid.unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry]);
        ChargeChange {
            payment: Some((PaymentChange::Recorded(payment, None), batch)),
            ..self.change(before, after)
        }
    }

    async fn current(&self) -> RecurringCharge {
        let (workspace_id, book_id) = (self.charge.workspace_id(), self.charge.book_id());
        let found = self
            .repository
            .find(workspace_id, book_id, self.charge.id())
            .await;
        found.unwrap().unwrap()
    }
}

async fn entries(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM finance.entries WHERE deleted_at IS NULL")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_book_keeps_at_most_500_open_charges(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    sqlx::query(concat!(
        "INSERT INTO finance.recurring_charges (",
        charge_columns!(),
        ") SELECT gen_random_uuid(), workspace_id, book_id, name, payment_method, card_id, \
         amount_cents, frequency, due_month, due_day, notice_day, category_id, subcategory_id, \
         responsible_id, is_active, notify, starts_on, paid_until, ended_on, external_reference, \
         version, enters_on_due, enters_from FROM finance.recurring_charges, generate_series(1, 498) WHERE id = $1"
    ))
    .bind(stored.charge.id())
    .execute(&pool)
    .await
    .unwrap();
    let another = || {
        let (workspace_id, book_id) = (stored.charge.workspace_id(), stored.charge.book_id());
        RecurringCharge::new(workspace_id, book_id, stored.charge.data().clone()).unwrap()
    };
    stored.create(&another()).await.unwrap();
    let refused = stored.create(&another()).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));

    let ended = stored.charge.changed(ChargeData {
        ended_on: Some(TODAY),
        ..stored.charge.data().clone()
    });
    let end = stored.change(&stored.charge, ended.unwrap());
    stored.repository.save(&end).await.unwrap();
    stored.create(&another()).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_charge_reads_back_as_written_only_in_its_workspace_and_book(pool: PgPool) {
    let stored = stored(&pool, |catalog, data| ChargeData {
        payment_method: PaymentMethod::CreditCard,
        card_id: Some(catalog.card),
        subcategory_id: Some(catalog.subcategory),
        schedule: ChargeSchedule::new(
            Frequency::Yearly,
            Some(2),
            BillingDay::new("due_day", 31).unwrap(),
            BillingDay::new("notice_day", 1).unwrap(),
        )
        .unwrap(),
        paid_until: Some(date!(2025 - 02 - 28)),
        external_reference: Some("linha 9".into()),
        enters_on_due: true,
        enters_from: Some(TODAY),
        ..data
    })
    .await;
    let (workspace_id, book_id) = (stored.charge.workspace_id(), stored.charge.book_id());
    assert!(stored.current().await == stored.charge);

    let repository = &stored.repository;
    repository
        .save(&stored.payment(&stored.charge))
        .await
        .unwrap();
    let other = Catalog::stored(&pool, workspace_id).await.book.book_id;
    for (workspace_id, book_id, expected) in [
        (workspace_id, book_id, 1),
        (workspace_id, other, 0),
        (Uuid::now_v7(), book_id, 0),
    ] {
        let id = stored.charge.id();
        let found = repository.find(workspace_id, book_id, id).await.unwrap();
        assert_eq!(usize::from(found.is_some()), expected);
        let listed = repository.list(workspace_id, &[book_id]).await.unwrap();
        assert_eq!(listed.len(), expected);
        let payments = repository.last_payments(workspace_id, book_id, id, 5).await;
        assert_eq!(payments.unwrap().len(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn a_change_from_another_workspace_writes_nothing(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let stranger = RecurringCharge::restore(
        stored.charge.id(),
        Uuid::now_v7(),
        stored.charge.book_id(),
        stored.charge.data().clone(),
        1,
        false,
    );
    let refused = stored
        .repository
        .save(&stored.change(
            &stranger,
            stranger.changed(stranger.data().clone()).unwrap(),
        ))
        .await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let foreign = Catalog::stored(&pool, Uuid::now_v7()).await;
    let data = charge_data(&foreign);
    let mixed = RecurringCharge::new(stored.charge.workspace_id(), stored.charge.book_id(), data);
    let refused = stored.create(&mixed.unwrap()).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert!(stored.current().await == stored.charge);
}

#[sqlx::test(migrations = false)]
async fn two_payments_of_the_same_cycle_at_once_create_one_expense(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let changes = [
        stored.payment(&stored.charge),
        stored.payment(&stored.charge),
    ];
    let (first, second) = tokio::join!(
        stored.repository.save(&changes[0]),
        stored.repository.save(&changes[1]),
    );
    assert_eq!([&first, &second].iter().filter(|r| r.is_ok()).count(), 1);
    let refused = first.and(second);
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(entries(&pool).await, 1);
    let paid = stored.current().await;
    assert_eq!(paid.data().paid_until, Some(date!(2026 - 02 - 10)));
}

#[sqlx::test(migrations = false)]
async fn an_old_version_is_refused_and_the_payments_come_newest_first(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let repository = &stored.repository;
    repository
        .save(&stored.payment(&stored.charge))
        .await
        .unwrap();
    let off = stored.charge.changed(ChargeData {
        is_active: false,
        ..stored.charge.data().clone()
    });
    let stale = stored.change(&stored.charge, off.unwrap());
    let refused = repository.save(&stale).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let paid = stored.current().await;
    assert!(paid.data().is_active);

    repository.save(&stored.payment(&paid)).await.unwrap();
    let (workspace_id, book_id) = (paid.workspace_id(), paid.book_id());
    let payments = repository.last_payments(workspace_id, book_id, paid.id(), 5);
    let due_dates: Vec<Date> = payments
        .await
        .unwrap()
        .iter()
        .map(|payment| payment.due_date)
        .collect();
    assert_eq!(due_dates, [date!(2026 - 03 - 10), date!(2026 - 02 - 10)]);
}

#[sqlx::test(migrations = false)]
async fn undoing_removes_the_expense_once_and_the_cycle_can_be_paid_again(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let payment = stored.payment(&stored.charge);
    stored.repository.save(&payment).await.unwrap();
    let Some((PaymentChange::Recorded(recorded, _), batch)) = &payment.payment else {
        panic!("a payment");
    };
    let paid = stored.current().await;
    let undo = || ChargeChange {
        payment: Some((
            PaymentChange::Undone(recorded.clone()),
            EntryBatch::new(&stored.actor).remove(batch.created()[0].clone()),
        )),
        ..stored.change(&paid, paid.payment_undone(recorded, TODAY).unwrap())
    };
    let changes = [undo(), undo()];
    let (first, second) = tokio::join!(
        stored.repository.save(&changes[0]),
        stored.repository.save(&changes[1]),
    );
    assert_eq!([&first, &second].iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(entries(&pool).await, 0);
    let undone = stored.current().await;
    assert!(undone.data() == stored.charge.data());
    let again = stored.payment(&undone);
    stored.repository.save(&again).await.unwrap();
    assert_eq!(entries(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn nothing_is_saved_with_a_category_removed_meanwhile(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let refused = stored
        .repository
        .save(&stored.payment(&stored.charge))
        .await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(entries(&pool).await, 0);
    assert!(stored.current().await == stored.charge);

    let kept = stored.charge.changed(ChargeData {
        is_active: false,
        ..stored.charge.data().clone()
    });
    let change = stored.change(&stored.charge, kept.unwrap());
    stored.repository.save(&change).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_charge_keeps_its_book_and_the_group_of_its_category(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let mut conn = pool.acquire().await.unwrap();
    let workspace_id = stored.charge.workspace_id();
    for (uses, id) in [
        (BOOK_USES, stored.charge.book_id()),
        (CATEGORY_USES, stored.charge.data().category_id),
    ] {
        assert!(is_used(&mut conn, uses, workspace_id, id).await.unwrap());
        let stranger = is_used(&mut conn, uses, Uuid::now_v7(), id).await;
        assert!(!stranger.unwrap());
    }
}

#[sqlx::test(migrations = false)]
async fn two_workers_claim_one_email_per_person_and_day_and_a_failure_waits_longer(pool: PgPool) {
    migrated(&pool).await;
    let repository = PostgresChargeRepository::new(pool.clone());
    let [workspace_id, person] = [Uuid::now_v7(), Uuid::now_v7()];
    let day = date!(2026 - 01 - 15);
    let mut now = datetime!(2026-01-15 11:00 UTC);
    let claim = async |now| {
        let (first, second, third) = tokio::join!(
            repository.claim_email(workspace_id, person, day, now),
            repository.claim_email(workspace_id, person, day, now),
            repository.claim_email(workspace_id, person, day, now),
        );
        let claimed = [first, second, third].map(Result::unwrap);
        let claimed: Vec<Uuid> = claimed.into_iter().flatten().collect();
        assert!(claimed.len() < 2, "{claimed:?}");
        claimed.first().copied()
    };
    let id = claim(now).await.unwrap();
    for minutes in [5, 10, 20, 40, 60, 60] {
        let wait = Duration::minutes(minutes);
        assert_eq!(claim(now + wait - Duration::SECOND).await, None);
        now += wait;
        assert_eq!(claim(now).await, Some(id), "{minutes}");
    }
    repository
        .email_sent(Uuid::now_v7(), id, now)
        .await
        .unwrap();
    now += Duration::HOUR;
    assert_eq!(claim(now).await, Some(id));
    repository.email_sent(workspace_id, id, now).await.unwrap();
    assert_eq!(claim(now + Duration::hours(5)).await, None);
    let tomorrow = day.next_day().unwrap();
    let next = repository.claim_email(workspace_id, person, tomorrow, now);
    assert_ne!(next.await.unwrap().unwrap(), id);

    repository.clear_emails(tomorrow).await.unwrap();
    let left: Vec<Date> = sqlx::query_scalar("SELECT day FROM finance.charge_emails")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [tomorrow]);
}

#[sqlx::test(migrations = false)]
async fn only_accounts_with_something_to_warn_about_are_visited(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let workspace_id = stored.charge.workspace_id();
    let visited = async || stored.repository.workspaces_with_notices().await.unwrap();
    assert_eq!(visited().await, [workspace_id]);
    let mut current = stored.charge.clone();
    let data = || stored.charge.data().clone();
    for (change, expected) in [
        (
            ChargeData {
                is_active: false,
                ..data()
            },
            0,
        ),
        (
            ChargeData {
                notify: false,
                ..data()
            },
            0,
        ),
        (data(), 1),
        (
            ChargeData {
                ended_on: Some(TODAY),
                ..data()
            },
            0,
        ),
    ] {
        let after = current.changed(change).unwrap();
        let change = stored.change(&current, after.clone());
        stored.repository.save(&change).await.unwrap();
        current = after;
        assert_eq!(visited().await.len(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn two_routines_at_once_enter_one_expense_and_only_marked_accounts_are_visited(pool: PgPool) {
    let due = date!(2026 - 02 - 10);
    let stored = stored(&pool, |_, data| ChargeData {
        enters_on_due: true,
        enters_from: Some(TODAY),
        ..data
    })
    .await;
    let (workspace_id, book_id) = (stored.charge.workspace_id(), stored.charge.book_id());
    let repository = &stored.repository;
    let entering = || {
        let (after, payment, entry) = stored.charge.entered(&stored.catalog.book, due).unwrap();
        assert!(payment.is_none());
        let batch = EntryBatch::from_event(workspace_id).create([entry]);
        ChargeChange {
            before: stored.charge.clone(),
            after,
            payment: Some((PaymentChange::Waiting, batch)),
            event: None,
        }
    };
    let visited = async |today| {
        let found = repository.workspaces_with_entering(today).await;
        found.unwrap().len()
    };
    assert_eq!(visited(TODAY.previous_day().unwrap()).await, 0);
    assert_eq!(visited(TODAY).await, 1);
    let changes = [entering(), entering()];
    let (first, second) = tokio::join!(repository.save(&changes[0]), repository.save(&changes[1]));
    assert_eq!([&first, &second].iter().filter(|r| r.is_ok()).count(), 1);
    assert!(matches!(first.and(second), Err(UseCaseError::Conflict(_))));
    assert_eq!(entries(&pool).await, 1);
    assert_eq!(visited(due).await, 0);
    assert_eq!(visited(date!(2026 - 03 - 01)).await, 1);

    let ids = [stored.charge.id()];
    let other = Uuid::now_v7();
    for (workspace_id, book_id, expected) in [
        (workspace_id, book_id, 1),
        (workspace_id, other, 0),
        (other, book_id, 0),
    ] {
        let waiting = repository.waiting(workspace_id, book_id, &ids).await;
        assert_eq!(waiting.unwrap().len(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn an_expense_typed_with_the_same_amount_near_the_due_date_is_found(pool: PgPool) {
    let stored = stored(&pool, |_, data| data).await;
    let book = &stored.catalog.book;
    let due = date!(2026 - 02 - 10);
    let found = async || {
        let equal = stored.repository.has_equal_expense(&stored.charge, due);
        equal.await.unwrap()
    };
    let data = EntryData {
        date: date!(2026 - 01 - 31),
        amount: stored.charge.data().amount,
        ..stored.catalog.entry(EntryGroup::Expense)
    };
    let entries = PostgresEntryRepository::new(pool.clone());
    let write = async |data: EntryData| {
        let entry = Entry::new(book, data).unwrap();
        let batch = EntryBatch::new(&stored.actor).create([entry]);
        entries.save(&batch).await.unwrap();
    };
    for another in [
        EntryData {
            date: date!(2026 - 01 - 30),
            ..data.clone()
        },
        EntryData {
            amount: cents(1),
            ..data.clone()
        },
        EntryData {
            status: EntryStatus::Cancelled,
            ..data.clone()
        },
        EntryData {
            payment_method: PaymentMethod::CreditCard,
            card_id: Some(stored.catalog.card),
            ..data.clone()
        },
        EntryData {
            origin: EntryOrigin::Charge(Uuid::now_v7()),
            ..data.clone()
        },
    ] {
        write(another).await;
        assert!(!found().await);
    }
    write(data).await;
    assert!(found().await);
}

fn day(cell: &str) -> Date {
    let parts: Vec<&str> = cell.split('/').collect();
    let month: u8 = parts[1].parse().unwrap();
    Date::from_calendar_date(
        parts[2].parse().unwrap(),
        month.try_into().unwrap(),
        parts[0].parse().unwrap(),
    )
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_charges_of_the_fictional_year_match_its_table(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let ana = FinanceMember {
        is_owner: true,
        ..member(year.owner.user_id())
    };
    let members = Arc::new(InMemoryFinanceMembers::default());
    members.set(year.owner.workspace_id(), vec![ana.clone()]);
    let context = FinanceContext::new(pool.clone(), members);
    let desk = context.charge_desk();
    let book_id = year.business.book.id();
    let rows = expected_table("Recurring charges on 2026-01-15", 0);
    assert_eq!(rows.len(), 6);
    let repository = PostgresChargeRepository::new(pool.clone());
    for row in &rows {
        let is_yearly = row[1] == "yearly, January";
        let frequency = if is_yearly {
            Frequency::Yearly
        } else {
            Frequency::Monthly
        };
        let data = ChargeData {
            name: row[0].split(" (").next().unwrap().into(),
            payment_method: PaymentMethod::Boleto,
            card_id: None,
            amount: cents(reais(row[4])),
            schedule: ChargeSchedule::new(
                frequency,
                is_yearly.then_some(1),
                BillingDay::new("due_day", row[3].parse().unwrap()).unwrap(),
                BillingDay::new("notice_day", row[2].parse().unwrap()).unwrap(),
            )
            .unwrap(),
            category_id: year.business.category("Marketing"),
            subcategory_id: None,
            responsible_id: ana.id,
            is_active: !row[0].contains("deactivated"),
            notify: true,
            starts_on: TODAY,
            paid_until: Some(day(row[5])),
            ended_on: None,
            external_reference: None,
            enters_on_due: false,
            enters_from: None,
        };
        let charge = RecurringCharge::new(year.owner.workspace_id(), book_id, data).unwrap();
        let action = Action::new(&year.owner, "charge.register", Uuid::now_v7());
        let entity = FinanceEntity::RecurringCharge;
        let event = audit::created(&year.owner, entity, charge.id(), vec![]).unwrap();
        repository.create(&charge, &action, &event).await.unwrap();
        if let Some((_, ended_on)) = row[0].split_once("ended on ") {
            let request = EndChargeRequest {
                book_id,
                id: charge.id(),
                version: 1,
                today: day(ended_on.trim_end_matches(')')),
            };
            let use_case = EndChargeUseCase::new(desk.clone());
            use_case.handle(&year.owner, request).await.unwrap();
        }
    }

    let request = ListChargesRequest {
        book_id,
        today: TODAY,
    };
    let listed = ListChargesUseCase::new(desk.clone())
        .handle(&year.owner, request)
        .await
        .unwrap();
    for row in &rows {
        let name = row[0].split(" (").next().unwrap();
        let mut found = listed.data.iter();
        let found = found
            .find(|details| details.charge.data().name == name)
            .unwrap();
        let date = |cell: &str| (cell != "none").then(|| day(cell));
        let without_note = |cell: &str| cell.replace(" at the end", "");
        assert_eq!(found.next_due_date, date(row[6]), "{name}");
        assert_eq!(found.next_notice_date, date(row[7]), "{name}");
        let count: u32 = without_note(row[8]).parse().unwrap();
        assert_eq!(found.late_count, count, "{name}");
        assert_eq!(found.late_total, reais(&without_note(row[9])), "{name}");
        let status = match found.status {
            crate::enterprise::entities::ChargeStatus::UpToDate => "Em dia",
            crate::enterprise::entities::ChargeStatus::Due => "Avisar",
            crate::enterprise::entities::ChargeStatus::Late => "Atrasado",
            crate::enterprise::entities::ChargeStatus::Ended => "Encerrada",
        };
        assert_eq!(status, row[10].split(" (").next().unwrap(), "{name}");
    }
    assert_eq!(listed.late.amount, reais("3.000,00"));
    assert_eq!(listed.late_deactivated.amount, reais("269,70"));

    let request = ListChargeNoticesRequest {
        today: TODAY,
        page: shared_kernel::PageRequest::default(),
    };
    let notices = ListChargeNoticesUseCase::new(desk)
        .handle(&year.owner, request)
        .await
        .unwrap();
    let names: Vec<&str> = notices
        .data
        .iter()
        .map(|(_, details)| details.charge.data().name.as_str())
        .collect();
    assert_eq!(names, ["Aluguel da sala", "Alvará", "Internet"]);
}
