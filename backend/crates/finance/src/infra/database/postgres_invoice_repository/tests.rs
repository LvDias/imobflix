use std::sync::Arc;
use std::time::Duration;

use time::macros::date;

use super::*;
use crate::application::action::Action;
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::{CardInstallments, EntryBatch};
use crate::application::invoice_change::moved;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::{CatalogRepository, EntryRepository};
use crate::application::usecases::entry::register::{RegisterEntryRequest, RegisterEntryUseCase};
use crate::application::usecases::entry::{EntryDesk, EntryFields};
use crate::application::usecases::invoice::InvoiceDesk;
use crate::application::usecases::invoice::get::{GetInvoiceRequest, GetInvoiceUseCase};
use crate::application::usecases::invoice::list_cards::{
    CardUsage, ListCardUsageRequest, ListCardUsageUseCase,
};
use crate::application::usecases::invoice::pay::{PayInvoiceRequest, PayInvoiceUseCase};
use crate::enterprise::entities::{
    BillingCalendar, BookRecord, EntryData, InstallmentPart, InvoiceStatus,
};
use crate::enterprise::value_objects::{BookKind, EntryGroup};
use crate::infra::database::{
    PostgresBookRepository, PostgresCatalogRepository, PostgresEntryListRepository,
    PostgresEntryRepository,
};
use crate::test_support::fictional_year::{FictionalYear, TODAY, expected_table, reais};
use crate::test_support::{Catalog, card, cents, insert_invoice_payment, migrated, owner};

const CLOSING: Date = date!(2025 - 12 - 25);

struct Scene {
    pool: PgPool,
    actor: Actor,
    catalog: Catalog,
    entries: PostgresEntryRepository,
    invoices: Arc<PostgresInvoiceRepository>,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let actor = owner(Uuid::now_v7());
        Self {
            pool: pool.clone(),
            catalog: Catalog::stored(pool, actor.workspace_id()).await,
            actor,
            entries: PostgresEntryRepository::new(pool.clone()),
            invoices: Arc::new(PostgresInvoiceRepository::new(pool.clone())),
        }
    }

    fn card(&self) -> &Card {
        &self.catalog.book.cards[0]
    }

    fn period(&self, day: Date) -> InvoicePeriod {
        let data = self.card().data();
        let days = BillingDays {
            closing: data.closing_day,
            due: data.due_day,
        };
        BillingCalendar::new(days, []).invoice_of(day)
    }

    async fn buy(&self, date: Date, amount: i64) -> Entry {
        let data = EntryData {
            date,
            amount: cents(amount),
            ..self.catalog.card_entry()
        };
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry.clone()]);
        self.entries.save(&batch).await.unwrap();
        entry
    }

    fn order(&self, expected_total: i64) -> PaymentOrder {
        PaymentOrder {
            actor: self.actor.clone(),
            action: Action::new(&self.actor, "invoice.pay", Uuid::now_v7()),
            card: self.card().clone(),
            period: self.period(CLOSING),
            account_id: self.catalog.account,
            paid_on: TODAY,
            expected_total,
        }
    }

    fn entry_move(&self, entry: &Entry, from: Date, to: Date) -> EntryMove {
        let (before, after) = (self.period(from), self.period(to));
        EntryMove {
            card: self.card().clone(),
            entry: entry.clone(),
            billed_before: from,
            billed_on: after.nearest_day_to(entry.data().date),
            event: moved(&self.actor, entry, &before, &after).unwrap(),
        }
    }

    async fn stored(&self, id: Uuid) -> Entry {
        let book = &self.catalog.book;
        let found = self
            .entries
            .find(book.workspace_id, book.book_id, &[id])
            .await;
        found.unwrap().remove(0)
    }

    async fn counts(&self) -> (i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.invoice_payments WHERE deleted_at IS NULL), \
             (SELECT count(*) FROM finance.invoice_moves), (SELECT count(*) FROM kernel.outbox)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn is_conflict(result: Result<impl Sized, UseCaseError>) -> bool {
    matches!(result, Err(UseCaseError::Conflict(_)))
}

fn is_refused(result: &Result<Uuid, UseCaseError>, text: &str) -> bool {
    matches!(result, Err(UseCaseError::Refused(message)) if message.contains(text))
}

fn desk(pool: &PgPool) -> InvoiceDesk {
    InvoiceDesk::new(
        BookAccess::new(
            Arc::new(PostgresBookRepository::new(pool.clone())),
            Arc::new(InMemoryFinanceMembers::default()),
        ),
        Arc::new(PostgresEntryRepository::new(pool.clone())),
        Arc::new(PostgresEntryListRepository::new(pool.clone())),
        Arc::new(PostgresInvoiceRepository::new(pool.clone())),
    )
}

async fn usage(pool: &PgPool, year: &FictionalYear, kind: BookKind) -> CardUsage {
    let request = ListCardUsageRequest {
        book_id: year.book(kind).book.id(),
        today: TODAY,
    };
    let use_case = ListCardUsageUseCase::new(desk(pool));
    let response = use_case.handle(&year.owner, request);
    response.await.unwrap().data.remove(0)
}

#[sqlx::test(migrations = false)]
async fn the_invoices_of_the_fictional_year_match_the_table_and_paying_moves_no_result(
    pool: PgPool,
) {
    let year = FictionalYear::load(&pool).await;
    for row in expected_table("Rule 7: cards", 1) {
        let kind = match row[0] {
            "Cartão PJ" => BookKind::Business,
            _ => BookKind::Personal,
        };
        let book = year.book(kind);
        let (month, due_year) = row[1].split_once('/').unwrap();
        let calendar = desk(&pool).calendar(&book.catalog.cards[0]).await.unwrap();
        let mut period = calendar.invoice_of(date!(2025 - 10 - 01));
        while (period.month().number(), period.month().year())
            != (month.parse().unwrap(), due_year.parse().unwrap())
        {
            period = calendar.after(&period);
        }
        let request = GetInvoiceRequest {
            book_id: book.book.id(),
            card_id: book.card(),
            closing_on: period.closing_on,
            today: TODAY,
        };
        let use_case = GetInvoiceUseCase::new(desk(&pool));
        let invoice = use_case.handle(&year.owner, request).await.unwrap().data;
        let totals = invoice.summary.totals;
        assert_eq!(totals.pending + totals.settled, reais(row[3]), "{row:?}");
        let status = match row[4] {
            "Paga" => InvoiceStatus::Paid,
            "Atrasada" => InvoiceStatus::Late,
            "Aberta" => InvoiceStatus::Open,
            other => panic!("{other}"),
        };
        assert_eq!(invoice.summary.status, Some(status), "{row:?}");
    }
    let business = usage(&pool, &year, BookKind::Business).await;
    assert_eq!((business.used, business.available), (288_715, 711_285));
    let personal = usage(&pool, &year, BookKind::Personal).await;
    assert_eq!((personal.used, personal.available), (91_019, 208_981));

    let snapshot = async || -> Vec<(Uuid, Date, i64, Uuid, bool)> {
        sqlx::query_as(
            "SELECT id, entry_date, amount_cents, category_id, status = 'cancelled' \
             FROM finance.entries ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    let request = PayInvoiceRequest {
        book_id: year.business.book.id(),
        card_id: year.business.card(),
        closing_on: CLOSING,
        action_id: Uuid::now_v7(),
        total: 247_500,
        account_id: year.business.catalog.accounts[0].id(),
        date: TODAY,
        today: TODAY,
    };
    let use_case = PayInvoiceUseCase::new(desk(&pool));
    let paid = use_case.handle(&year.owner, request).await.unwrap().data;
    assert_eq!((paid.payment.total, paid.payment.entry_count), (247_500, 2));
    assert_eq!(usage(&pool, &year, BookKind::Business).await.used, 41_215);
    assert_eq!(snapshot().await, before);
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_book_neither_reads_nor_changes_an_invoice(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.buy(CLOSING, 100).await;
    let id = scene.invoices.pay(&scene.order(100)).await.unwrap();
    let pending = scene.buy(CLOSING, 70).await;
    let payment = scene.invoices.payment(scene.card(), id).await.unwrap();
    let payment = payment.unwrap();
    let change = |workspace_id| {
        let card = scene.card();
        BookRecord::restore(
            card.id(),
            workspace_id,
            card.book_id(),
            card.data().clone(),
            card.version(),
            false,
        )
    };
    sqlx::query("INSERT INTO finance.card_previous_days VALUES ($1, $2, $3, '2025-06-01', 10, 20)")
        .bind(scene.actor.workspace_id())
        .bind(scene.card().book_id())
        .bind(scene.card().id())
        .execute(&pool)
        .await
        .unwrap();
    let sibling = Catalog::stored(&pool, scene.actor.workspace_id()).await;
    let elsewhere = BookRecord::restore(
        scene.card().id(),
        scene.actor.workspace_id(),
        sibling.book.book_id,
        scene.card().data().clone(),
        1,
        false,
    );
    let before = scene.counts().await;
    for card in [change(Uuid::now_v7()), elsewhere] {
        let (workspace_id, book_id) = (card.workspace_id(), card.book_id());
        let invoices = &scene.invoices;
        let days = invoices.previous_days(workspace_id, book_id).await;
        assert!(days.unwrap().is_empty());
        let billed = invoices.billed_days(workspace_id, book_id).await;
        assert!(billed.unwrap().is_empty());
        let period = scene.period(CLOSING);
        assert!(invoices.entries(&card, &period).await.unwrap().is_empty());
        assert!(invoices.payments(&card, CLOSING).await.unwrap().is_empty());
        assert!(invoices.payment(&card, id).await.unwrap().is_none());
        assert!(is_conflict(
            invoices.undo(&scene.actor, &card, &payment).await
        ));
        let order = PaymentOrder {
            card: card.clone(),
            ..scene.order(70)
        };
        assert!(is_conflict(invoices.pay(&order).await));
        let moving = EntryMove {
            card,
            ..scene.entry_move(&pending, CLOSING, date!(2026 - 01 - 25))
        };
        assert!(is_conflict(invoices.move_entry(&moving).await));
    }
    assert_eq!(scene.counts().await, before);
    assert_eq!(
        scene.stored(entry.id()).await.data().invoice_payment_id,
        Some(id)
    );
    let days = scene
        .invoices
        .previous_days(scene.actor.workspace_id(), scene.card().book_id())
        .await;
    assert_eq!(days.unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn five_people_at_once_pay_once_and_so_does_a_repeated_request(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.buy(CLOSING, 100).await;
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let (order, invoices) = (scene.order(100), scene.invoices.clone());
            tokio::spawn(async move { invoices.pay(&order).await })
        })
        .collect();
    let mut paid = Vec::new();
    for task in tasks {
        match task.await.unwrap() {
            Ok(id) => paid.push(id),
            refused => assert!(is_refused(&refused, "nada a pagar"), "{refused:?}"),
        }
    }
    assert_eq!(paid.len(), 1);
    assert_eq!(scene.counts().await, (1, 0, 3));

    scene.buy(CLOSING, 70).await;
    let action = scene.order(70).action;
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let order = PaymentOrder {
                action: action.clone(),
                ..scene.order(70)
            };
            let invoices = scene.invoices.clone();
            tokio::spawn(async move { invoices.pay(&order).await.unwrap() })
        })
        .collect();
    let mut answers = Vec::new();
    for task in tasks {
        answers.push(task.await.unwrap());
    }
    assert!(answers.iter().all(|id| id == &answers[0]));
    let payments = scene.invoices.payments(scene.card(), CLOSING).await;
    let payments: Vec<_> = payments
        .unwrap()
        .into_iter()
        .map(|payment| (payment.id, payment.total, payment.entry_count))
        .collect();
    assert_eq!(payments, [(paid[0], 100, 1), (answers[0], 70, 1)]);
}

#[sqlx::test(migrations = false)]
async fn an_entry_on_its_way_in_is_waited_for_and_changes_the_total(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.buy(CLOSING, 100_000).await;
    let mut writing = pool.begin().await.unwrap();
    let late = Entry::new(
        &scene.catalog.book,
        EntryData {
            date: CLOSING,
            amount: cents(25_000),
            ..scene.catalog.card_entry()
        },
    )
    .unwrap();
    let batch = EntryBatch::new(&scene.actor).create([late]);
    write_entries(&mut writing, &batch).await.unwrap();
    let order = scene.order(100_000);
    let action = order.action.clone();
    let invoices = scene.invoices.clone();
    let waiting = tokio::spawn(async move { invoices.pay(&order).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!waiting.is_finished());
    writing.commit().await.unwrap();
    let refused = waiting.await.unwrap();
    assert!(is_refused(&refused, "R$ 1.250,00"), "{refused:?}");
    assert!(scene.stored(entry.id()).await == entry);
    assert_eq!(scene.counts().await, (0, 0, 2));

    let again = PaymentOrder {
        action,
        ..scene.order(125_000)
    };
    scene.invoices.pay(&again).await.unwrap();
    assert_eq!(scene.counts().await.0, 1);
}

#[sqlx::test(migrations = false)]
async fn undoing_twice_at_once_undoes_once_and_only_its_own_entries(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let first = scene.buy(CLOSING, 100).await;
    let id = scene.invoices.pay(&scene.order(100)).await.unwrap();
    let second = scene.buy(CLOSING, 70).await;
    let other = scene.invoices.pay(&scene.order(70)).await.unwrap();
    let payment = scene.invoices.payment(scene.card(), id).await.unwrap();
    let payment = payment.unwrap();
    let tasks: Vec<_> = (0..3)
        .map(|_| {
            let (invoices, actor) = (scene.invoices.clone(), scene.actor.clone());
            let (card, payment) = (scene.card().clone(), payment.clone());
            tokio::spawn(async move { invoices.undo(&actor, &card, &payment).await })
        })
        .collect();
    let mut undone = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => undone += 1,
            Err(error) => assert!(matches!(error, UseCaseError::Conflict(_)), "{error}"),
        }
    }
    assert_eq!(undone, 1);
    assert!(scene.stored(first.id()).await.data() == first.data());
    assert_eq!(
        scene.stored(second.id()).await.data().invoice_payment_id,
        Some(other)
    );
    let gone = scene.invoices.payment(scene.card(), id).await;
    assert_eq!(gone.unwrap(), None);
}

#[sqlx::test(migrations = false)]
async fn what_was_removed_or_changed_meanwhile_is_a_conflict(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.buy(CLOSING, 100).await;
    let id = scene.invoices.pay(&scene.order(100)).await.unwrap();
    let payment = scene.invoices.payment(scene.card(), id).await.unwrap();
    let payment = payment.unwrap();
    let paid = scene.stored(entry.id()).await;
    let pending = scene.buy(CLOSING, 70).await;
    let january = date!(2026 - 01 - 25);
    let before = scene.counts().await;
    let stale = scene.entry_move(&entry, CLOSING, january);
    assert!(is_conflict(scene.invoices.move_entry(&stale).await));
    let wrong_place = EntryMove {
        billed_before: january,
        ..scene.entry_move(&pending, CLOSING, january)
    };
    assert!(is_conflict(scene.invoices.move_entry(&wrong_place).await));
    for (change, back) in [
        (
            "UPDATE finance.accounts SET deleted_at = now()",
            "UPDATE finance.accounts SET deleted_at = NULL",
        ),
        (
            "UPDATE finance.cards SET deleted_at = now()",
            "UPDATE finance.cards SET deleted_at = NULL",
        ),
        (
            "UPDATE finance.cards SET version = 2",
            "UPDATE finance.cards SET version = 1",
        ),
        (
            "UPDATE finance.books SET deleted_at = now()",
            "UPDATE finance.books SET deleted_at = NULL",
        ),
    ] {
        sqlx::query(change).execute(&pool).await.unwrap();
        assert!(is_conflict(scene.invoices.pay(&scene.order(70)).await));
        if !change.contains("accounts") {
            let undone = scene.invoices.undo(&scene.actor, scene.card(), &payment);
            assert!(is_conflict(undone.await), "{change}");
            let moving = scene.entry_move(&pending, CLOSING, january);
            assert!(is_conflict(scene.invoices.move_entry(&moving).await));
        }
        sqlx::query(back).execute(&pool).await.unwrap();
    }
    assert_eq!(scene.counts().await, before);
    assert!(scene.stored(entry.id()).await == paid);
}

#[sqlx::test(migrations = false)]
async fn a_move_lasts_until_the_date_of_the_entry_changes(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let january = date!(2026 - 01 - 25);
    let entry = scene.buy(CLOSING, 100).await;
    let invoices = &scene.invoices;
    let moving = scene.entry_move(&entry, CLOSING, january);
    invoices.move_entry(&moving).await.unwrap();
    assert_eq!(
        invoices.billed_on(&entry).await.unwrap(),
        date!(2025 - 12 - 26)
    );
    let in_invoice = async |day| {
        let found = invoices.entries(scene.card(), &scene.period(day)).await;
        found.unwrap().len()
    };
    assert_eq!(
        (in_invoice(CLOSING).await, in_invoice(january).await),
        (0, 1)
    );
    let book = &scene.catalog.book;
    let billed = invoices.billed_days(book.workspace_id, book.book_id).await;
    let billed = billed.unwrap();
    assert_eq!(billed.len(), 1);
    assert_eq!(billed[0].billed_on, date!(2025 - 12 - 26));
    let nothing = invoices.pay(&scene.order(100)).await;
    assert!(is_refused(&nothing, "nada a pagar"));

    let data = EntryData {
        date: date!(2025 - 12 - 01),
        ..entry.data().clone()
    };
    let after = entry.changed(book, 1, data).unwrap();
    let batch = EntryBatch::new(&scene.actor).update(entry, after);
    scene.entries.save(&batch).await.unwrap();
    assert_eq!(
        (in_invoice(CLOSING).await, in_invoice(january).await),
        (1, 0)
    );
    let changed = scene.stored(batch.updated()[0].0.id()).await;
    let again = scene.entry_move(&changed, date!(2025 - 12 - 01), date!(2025 - 11 - 25));
    invoices.move_entry(&again).await.unwrap();
    assert_eq!(in_invoice(date!(2025 - 11 - 25)).await, 1);
    assert_eq!(scene.counts().await, (0, 1, 4));
}

#[sqlx::test(migrations = false)]
async fn the_old_days_that_the_settings_stored_keep_the_closed_invoices(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.buy(CLOSING, 100).await;
    let before = scene.card();
    let after = BookRecord::restore(
        before.id(),
        before.workspace_id(),
        before.book_id(),
        card("Cartão", 1_000_000, 10, 20),
        2,
        false,
    );
    let event = crate::application::audit::updated(
        &scene.actor,
        crate::application::audit::FinanceEntity::Card,
        before.id(),
        vec![],
        vec![],
    )
    .unwrap();
    PostgresCatalogRepository::new(pool.clone())
        .update(before, &after, TODAY, &event)
        .await
        .unwrap();
    let calendar = desk(&pool).calendar(&after).await.unwrap();
    let closed = calendar.invoice_of(CLOSING);
    assert_eq!(closed, scene.period(CLOSING));
    assert_eq!(calendar.after(&closed).closing_on, date!(2026 - 02 - 10));
    let order = PaymentOrder {
        card: after,
        period: closed,
        ..scene.order(100)
    };
    scene.invoices.pay(&order).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_payment_of_another_card(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.buy(CLOSING, 100).await;
    for workspace_id in [scene.actor.workspace_id(), Uuid::now_v7()] {
        let other = Catalog::stored(&pool, workspace_id).await;
        let id = insert_invoice_payment(&pool, &other.book.cards[0], other.account, CLOSING).await;
        let error = sqlx::query(
            "UPDATE finance.entries SET status = 'settled', invoice_payment_id = $2 WHERE id = $1",
        )
        .bind(entry.id())
        .bind(id)
        .execute(&pool)
        .await
        .unwrap_err();
        assert!(
            error
                .as_database_error()
                .unwrap()
                .is_foreign_key_violation()
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_move_stays_forgotten_when_the_old_date_or_card_returns(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let january = date!(2026 - 01 - 25);
    let bought = scene.buy(CLOSING, 100).await;
    let plain = scene.catalog.entry(EntryGroup::Expense);
    let another_date = EntryData {
        date: date!(2025 - 12 - 01),
        ..bought.data().clone()
    };
    let off_the_card = EntryData {
        payment_method: plain.payment_method,
        account_id: plain.account_id,
        card_id: None,
        ..bought.data().clone()
    };
    let change = async |data: EntryData| {
        let before = scene.stored(bought.id()).await;
        let after = before
            .changed(&scene.catalog.book, before.version(), data)
            .unwrap();
        let batch = EntryBatch::new(&scene.actor).update(before, after);
        scene.entries.save(&batch).await.unwrap();
    };
    let billed_on = async || {
        let entry = scene.stored(bought.id()).await;
        scene.invoices.billed_on(&entry).await.unwrap()
    };
    for elsewhere in [another_date, off_the_card] {
        let entry = scene.stored(bought.id()).await;
        let moving = scene.entry_move(&entry, CLOSING, january);
        scene.invoices.move_entry(&moving).await.unwrap();
        let renamed = EntryData {
            description: "Outro nome".into(),
            ..bought.data().clone()
        };
        change(renamed).await;
        assert_eq!(billed_on().await, date!(2025 - 12 - 26));
        change(elsewhere).await;
        change(bought.data().clone()).await;
        assert_eq!(billed_on().await, CLOSING);
    }
}

#[sqlx::test(migrations = false)]
async fn a_removed_entry_leaves_the_used_limit_and_the_invoice(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let removed = scene.buy(CLOSING, 100).await;
    scene.buy(CLOSING, 70).await;
    let batch = EntryBatch::new(&scene.actor).remove(removed);
    scene.entries.save(&batch).await.unwrap();
    let book = &scene.catalog.book;
    let billed = scene
        .invoices
        .billed_days(book.workspace_id, book.book_id)
        .await
        .unwrap();
    assert_eq!(billed.iter().map(|day| day.totals.pending).sum::<i64>(), 70);
    let period = scene.period(CLOSING);
    let entries = scene.invoices.entries(scene.card(), &period).await;
    assert_eq!(entries.unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_in_installments_puts_one_part_in_each_invoice(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    sqlx::query("UPDATE finance.cards SET closing_day = 28")
        .execute(&pool)
        .await
        .unwrap();
    let data = scene.catalog.card_entry();
    let request = RegisterEntryRequest {
        book_id: scene.catalog.book.book_id,
        action_id: Uuid::now_v7(),
        fields: EntryFields {
            date: date!(2027 - 01 - 30),
            description: data.description,
            category_id: data.category_id,
            subcategory_id: None,
            payment_method: data.payment_method,
            account_id: None,
            card_id: data.card_id,
            amount: cents(300),
            status: data.status,
            frequency: data.frequency,
            note: None,
        },
        external_reference: None,
        installments: Some(3),
    };
    let entry_desk = EntryDesk::new(
        BookAccess::new(
            Arc::new(PostgresBookRepository::new(pool.clone())),
            Arc::new(InMemoryFinanceMembers::default()),
        ),
        Arc::new(PostgresEntryRepository::new(pool.clone())),
        Arc::new(PostgresEntryListRepository::new(pool.clone())),
        scene.invoices.clone(),
    );
    let use_case = RegisterEntryUseCase::new(entry_desk);
    let created = use_case.handle(&scene.actor, request).await.unwrap().data;
    let days = BillingDays {
        closing: BillingDay::new("closing_day", 28).unwrap(),
        due: scene.card().data().due_day,
    };
    let calendar = BillingCalendar::new(days, []);
    for (part, closing_on) in created.iter().zip([
        date!(2027 - 02 - 28),
        date!(2027 - 03 - 28),
        date!(2027 - 04 - 28),
    ]) {
        let period = calendar.invoice_of(closing_on);
        let found = scene.invoices.entries(scene.card(), &period).await.unwrap();
        let ids: Vec<_> = found.iter().map(Entry::id).collect();
        assert_eq!(ids, [part.entry.id()], "{closing_on}");
    }
}

#[sqlx::test(migrations = false)]
async fn installments_placed_by_old_days_of_the_card_are_a_conflict_and_save_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let parts = InstallmentPart::split(CLOSING, cents(300), 3).unwrap();
    let book = &scene.catalog.book;
    let entries = Entry::installments(book, scene.catalog.card_entry(), &parts).unwrap();
    let installments = CardInstallments {
        card: scene.card().clone(),
        billed_on: entries
            .iter()
            .map(|entry| (entry.id(), entry.data().date))
            .collect(),
    };
    let batch = EntryBatch::new(&scene.actor)
        .create(entries)
        .bill(Some(installments));
    sqlx::query("UPDATE finance.cards SET version = 2")
        .execute(&pool)
        .await
        .unwrap();
    assert!(is_conflict(scene.entries.save(&batch).await));
    assert_eq!(scene.counts().await, (0, 0, 0));
    let saved = scene.invoices.billed_days(book.workspace_id, book.book_id);
    assert!(saved.await.unwrap().is_empty());
}
