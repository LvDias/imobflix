use std::sync::Arc;

use shared_kernel::Actor;
use time::macros::date;

use super::*;
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::EntryRepository;
use crate::application::usecases::reconciliation::get::{
    GetReconciliationRequest, GetReconciliationResponse, GetReconciliationUseCase,
};
use crate::application::usecases::transfer::pair::{PairEntriesRequest, PairEntriesUseCase};
use crate::application::usecases::transfer::register::{
    RegisterTransferRequest, RegisterTransferUseCase,
};
use crate::application::usecases::transfer::register_personal_money::{
    RegisterPersonalMoneyRequest, RegisterPersonalMoneyUseCase,
};
use crate::application::usecases::transfer::remove::{
    RemoveTransferRequest, RemoveTransferUseCase,
};
use crate::application::usecases::transfer::scene::{chosen, side, status};
use crate::application::usecases::transfer::{NewSide, SideFields, TransferDesk};
use crate::enterprise::entities::{Entry, EntryData};
use crate::enterprise::value_objects::BookKind;
use crate::infra::database::{PostgresBookRepository, PostgresEntryRepository};
use crate::test_support::fictional_year::{FictionalYear, expected_table, reais};
use crate::test_support::{Catalog, insert_book, insert_catalog, insert_transfer, migrated, owner};

fn access(pool: &PgPool) -> BookAccess {
    BookAccess::new(
        Arc::new(PostgresBookRepository::new(pool.clone())),
        Arc::new(InMemoryFinanceMembers::default()),
    )
}

fn desk(pool: &PgPool) -> TransferDesk {
    TransferDesk::new(
        access(pool),
        Arc::new(PostgresEntryRepository::new(pool.clone())),
        Arc::new(PostgresTransferRepository::new(pool.clone())),
    )
}

struct Scene {
    pool: PgPool,
    repository: PostgresTransferRepository,
    actor: Actor,
    company: Catalog,
    personal: Catalog,
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let actor = owner(Uuid::now_v7());
        let workspace_id = actor.workspace_id();
        let company = Catalog::stored(&pool, workspace_id).await;
        let book = insert_book(&pool, workspace_id, "Pessoal", BookKind::Personal).await;
        let personal = Catalog::for_book(workspace_id, book.id());
        insert_catalog(&pool, &personal.book).await.unwrap();
        Self {
            repository: PostgresTransferRepository::new(pool.clone()),
            pool,
            actor,
            company,
            personal,
        }
    }

    fn sides(&self, id: Uuid) -> [Entry; 2] {
        [
            (&self.company, EntryGroup::Withdrawal),
            (&self.personal, EntryGroup::Income),
        ]
        .map(|(catalog, group)| {
            let data = EntryData {
                transfer_id: Some(id),
                ..catalog.entry(group)
            };
            Entry::new(&catalog.book, data).unwrap()
        })
    }

    async fn store(&self, catalog: &Catalog, group: EntryGroup) -> Entry {
        self.store_data(catalog, catalog.entry(group)).await
    }

    async fn store_data(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry.clone()]);
        let entries = PostgresEntryRepository::new(self.pool.clone());
        entries.save(&batch).await.unwrap();
        entry
    }

    async fn counts(&self) -> (i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.transfers), \
             (SELECT count(*) FROM finance.entries), (SELECT count(*) FROM finance.actions), \
             (SELECT count(*) FROM kernel.outbox)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn filter(book_id: Uuid) -> ReconciliationFilter {
    ReconciliationFilter {
        book_id,
        first_day: date!(2026 - 01 - 01),
        last_day: date!(2026 - 12 - 31),
        is_paired: false,
    }
}

#[sqlx::test(migrations = false)]
async fn both_sides_are_saved_once_or_nothing_is(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = Uuid::now_v7();
    let action = Action::new(&scene.actor, "transfer.register", Uuid::now_v7());
    let batch = EntryBatch::new(&scene.actor).create(scene.sides(id));
    let write = TransferWrite {
        id,
        known_entries: vec![],
        batch: &batch,
        action: Some(&action),
    };
    sqlx::query("UPDATE finance.categories SET deleted_at = now() WHERE id = $1")
        .bind(scene.personal.category(EntryGroup::Income))
        .execute(&scene.pool)
        .await
        .unwrap();
    let refused = scene.repository.write(&write).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.counts().await, (0, 0, 0, 0));
    assert_eq!(scene.repository.registered_by(&action).await.unwrap(), None);

    sqlx::query("UPDATE finance.categories SET deleted_at = NULL")
        .execute(&scene.pool)
        .await
        .unwrap();
    assert_eq!(scene.repository.write(&write).await.unwrap(), id);
    let other_id = Uuid::now_v7();
    let other = EntryBatch::new(&scene.actor).create(scene.sides(other_id));
    let again = TransferWrite {
        id: other_id,
        batch: &other,
        known_entries: vec![],
        action: Some(&action),
    };
    assert_eq!(scene.repository.write(&again).await.unwrap(), id);
    assert_eq!(scene.counts().await, (1, 2, 1, 2));
    let registered = scene.repository.registered_by(&action).await.unwrap();
    assert_eq!(registered, Some(id));
    let colleague = owner(scene.actor.workspace_id());
    let stranger = owner(Uuid::now_v7());
    for other in [
        Action::new(&colleague, action.operation, action.id),
        Action::new(&stranger, action.operation, action.id),
        Action::new(&scene.actor, "transfer.pair", action.id),
    ] {
        let registered = scene.repository.registered_by(&other).await.unwrap();
        assert_eq!(registered, None);
    }
}

#[sqlx::test(migrations = false)]
async fn a_side_that_came_meanwhile_stops_the_writing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = Uuid::now_v7();
    let [sent, received] = scene.sides(id);
    let batch = EntryBatch::new(&scene.actor).create([sent.clone(), received.clone()]);
    let write = TransferWrite {
        id,
        known_entries: vec![],
        batch: &batch,
        action: None,
    };
    scene.repository.write(&write).await.unwrap();
    let batch = EntryBatch::new(&scene.actor).remove(sent.clone());
    for (known_entries, accepted) in [
        (vec![sent.id()], false),
        (vec![sent.id(), Uuid::now_v7()], false),
        (vec![received.id(), sent.id()], true),
    ] {
        let write = TransferWrite {
            id,
            known_entries,
            batch: &batch,
            action: None,
        };
        assert_eq!(scene.repository.write(&write).await.is_ok(), accepted);
    }
}

#[sqlx::test(migrations = false)]
async fn a_writing_waits_for_the_one_that_holds_the_transfer(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = Uuid::now_v7();
    let [sent, received] = scene.sides(id);
    let known_entries = vec![sent.id(), received.id()];
    let batch = EntryBatch::new(&scene.actor).create([sent.clone(), received]);
    let write = TransferWrite {
        id,
        known_entries: vec![],
        batch: &batch,
        action: None,
    };
    scene.repository.write(&write).await.unwrap();
    let mut holder = scene.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.transfers WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *holder)
        .await
        .unwrap();
    let batch = EntryBatch::new(&scene.actor).remove(sent);
    let write = TransferWrite {
        id,
        known_entries,
        batch: &batch,
        action: None,
    };
    let wait = std::time::Duration::from_secs(1);
    let held = tokio::time::timeout(wait, scene.repository.write(&write)).await;
    assert!(held.is_err());
    holder.rollback().await.unwrap();
    scene.repository.write(&write).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn only_live_entries_without_a_pair_up_to_five_days_away_are_offered(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let day = date!(2026 - 03 - 10);
    let at = |catalog: &Catalog, group: EntryGroup, days: i64| EntryData {
        date: day + time::Duration::days(days),
        ..catalog.entry(group)
    };
    let cancelled = |data: EntryData| EntryData {
        status: EntryStatus::Cancelled,
        ..data
    };
    let sent = at(&scene.company, EntryGroup::Withdrawal, 0);
    let received = |days| at(&scene.personal, EntryGroup::Income, days);
    let alone = scene.store_data(&scene.company, sent.clone()).await;
    scene
        .store_data(&scene.company, cancelled(sent.clone()))
        .await;
    let removed_sent = scene.store_data(&scene.company, sent).await;
    let mut offered = Vec::new();
    for days in [-6, -5, 5, 6] {
        let entry = scene.store_data(&scene.personal, received(days)).await;
        if days.abs() == 5 {
            offered.push(entry.id());
        }
    }
    scene
        .store_data(&scene.personal, cancelled(received(0)))
        .await;
    let removed_received = scene.store_data(&scene.personal, received(0)).await;
    let paired = EntryData {
        transfer_id: Some(insert_transfer(&scene.pool, scene.actor.workspace_id()).await),
        ..received(0)
    };
    scene.store_data(&scene.personal, paired).await;
    sqlx::query("UPDATE finance.entries SET deleted_at = now() WHERE id = ANY ($1)")
        .bind([removed_sent.id(), removed_received.id()])
        .execute(&scene.pool)
        .await
        .unwrap();

    let workspace_id = scene.actor.workspace_id();
    let ids = [alone.id()];
    let personal = scene.personal.book.book_id;
    let suggested = scene.repository.suggestions(workspace_id, personal, &ids);
    let suggested: Vec<Uuid> = suggested
        .await
        .unwrap()
        .iter()
        .map(|(_, entry)| entry.id())
        .collect();
    assert_eq!(suggested, offered);

    let filter = filter(scene.company.book.book_id);
    let page = PageRequest::default();
    let listed = scene.repository.reconciliation(workspace_id, &filter, page);
    let listed = listed.await.unwrap();
    let listed_ids: Vec<Uuid> = listed.entries.iter().map(Entry::id).collect();
    assert_eq!(listed_ids, ids);
    assert_eq!(listed.totals.len(), 1);
    assert_eq!(listed.totals[0].count, 1);
}

#[sqlx::test(migrations = false)]
async fn each_page_has_its_own_entries_and_the_totals_of_the_whole_year(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let mut expected = Vec::new();
    for day in [5, 3, 1, 4, 2] {
        let data = EntryData {
            date: date!(2026 - 02 - 01).replace_day(day).unwrap(),
            ..scene.company.entry(EntryGroup::Withdrawal)
        };
        let cents = data.amount.cents();
        let entry = scene.store_data(&scene.company, data).await;
        expected.push((day, entry.id(), cents));
    }
    expected.sort_unstable();
    let sum = expected.iter().map(|(_, _, cents)| cents).sum();
    let last_year = EntryData {
        date: date!(2025 - 12 - 31),
        ..scene.company.entry(EntryGroup::Withdrawal)
    };
    scene.store_data(&scene.company, last_year).await;
    let use_case = GetReconciliationUseCase::new(
        access(&scene.pool),
        Arc::new(PostgresEntryRepository::new(scene.pool.clone())),
        Arc::new(PostgresTransferRepository::new(scene.pool.clone())),
    );
    for (page, on_page) in [
        (1, &expected[..2]),
        (2, &expected[2..4]),
        (3, &expected[4..]),
        (4, &[]),
    ] {
        let request = GetReconciliationRequest {
            company_book_id: scene.company.book.book_id,
            personal_book_id: scene.personal.book.book_id,
            year: 2026,
            is_paired: false,
            page: PageRequest { page, per_page: 2 },
        };
        let listed = use_case.handle(&scene.actor, request).await.unwrap();
        let ids: Vec<Uuid> = listed.data.iter().map(|row| row.entry.entry.id()).collect();
        let on_page: Vec<Uuid> = on_page.iter().map(|(_, id, _)| *id).collect();
        assert_eq!(ids, on_page, "page {page}");
        assert_eq!(listed.meta.total, 5);
        assert_eq!(listed.totals.len(), 1);
        assert_eq!((listed.totals[0].count, listed.totals[0].cents), (5, sum));
    }
}

#[sqlx::test(migrations = false)]
async fn two_people_pairing_the_same_entry_at_once_pair_it_once(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let desk = desk(&scene.pool);
    let sent = scene.store(&scene.company, EntryGroup::Withdrawal).await;
    let paid = RegisterPersonalMoneyUseCase::new(desk.clone())
        .handle(
            &scene.actor,
            RegisterPersonalMoneyRequest {
                action_id: Uuid::now_v7(),
                book_id: scene.company.book.book_id,
                date: sent.data().date,
                amount: sent.data().amount,
                status: sent.data().status,
                description: "Material".into(),
                note: None,
                expense: side(&scene.company, EntryGroup::Expense).fields,
                receiver: side(&scene.company, EntryGroup::Contribution).fields,
                sender: None,
            },
        )
        .await
        .unwrap()
        .data;
    let contribution = paid.receiver.entry.entry;
    for (entry, group) in [
        (sent, EntryGroup::Income),
        (contribution, EntryGroup::Expense),
    ] {
        let mut attempts = Vec::new();
        for _ in 0..4 {
            let other = scene.store(&scene.personal, group).await;
            let use_case = PairEntriesUseCase::new(desk.clone());
            let entries = [chosen(&entry), chosen(&other)];
            let actor = owner(scene.actor.workspace_id());
            attempts.push(tokio::spawn(async move {
                let request = PairEntriesRequest { entries };
                status(use_case.handle(&actor, request).await)
            }));
        }
        let mut answers = Vec::new();
        for attempt in attempts {
            answers.push(attempt.await.unwrap());
        }
        answers.sort_unstable();
        assert_eq!(answers, [200, 409, 409, 409]);
    }
    let paired: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.entries WHERE book_id = $1 AND transfer_id IS NOT NULL",
    )
    .bind(scene.personal.book.book_id)
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert_eq!(paired, 2);
}

#[sqlx::test(migrations = false)]
async fn another_workspace_reads_and_links_nothing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = Uuid::now_v7();
    let [sent, received] = scene.sides(id);
    let batch = EntryBatch::new(&scene.actor).create([sent.clone(), received.clone()]);
    let write = TransferWrite {
        id,
        known_entries: vec![],
        batch: &batch,
        action: None,
    };
    scene.repository.write(&write).await.unwrap();
    let alone = scene.store(&scene.company, EntryGroup::Withdrawal).await;
    scene.store(&scene.personal, EntryGroup::Income).await;
    let [company, personal] = [&scene.company, &scene.personal].map(|book| book.book.book_id);
    let page = PageRequest::default();
    for (workspace_id, found) in [(scene.actor.workspace_id(), true), (Uuid::now_v7(), false)] {
        let transfer_ids = [id];
        let entries = scene.repository.entries_of(workspace_id, &transfer_ids);
        assert_eq!(entries.await.unwrap().len(), if found { 2 } else { 0 });
        let ids = [alone.id()];
        let suggested = scene.repository.suggestions(workspace_id, personal, &ids);
        assert_eq!(!suggested.await.unwrap().is_empty(), found);
        let filter = filter(company);
        let listed = scene.repository.reconciliation(workspace_id, &filter, page);
        let listed = listed.await.unwrap();
        assert_eq!(!listed.entries.is_empty(), found);
        assert_eq!(!listed.totals.is_empty(), found);
    }

    let stranger = owner(Uuid::now_v7());
    let batch = EntryBatch::new(&stranger).remove(sent).remove(received);
    let known_entries = batch.removed().iter().map(Entry::id).collect();
    let write = TransferWrite {
        id,
        known_entries,
        batch: &batch,
        action: None,
    };
    let refused = scene.repository.write(&write).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));

    let foreign = Catalog::stored(&scene.pool, stranger.workspace_id()).await;
    let data = EntryData {
        transfer_id: Some(id),
        ..foreign.entry(EntryGroup::Withdrawal)
    };
    let entry = Entry::new(&foreign.book, data).unwrap();
    let batch = EntryBatch::new(&stranger).create([entry]);
    let entries = PostgresEntryRepository::new(scene.pool.clone());
    assert!(entries.save(&batch).await.is_err());
}

async fn totals(pool: &PgPool) -> Vec<(Uuid, i32, Uuid, String, i64)> {
    sqlx::query_as(
        "SELECT book_id, extract(month FROM entry_date)::int4, category_id, status, \
         sum(amount_cents)::bigint FROM finance.entries WHERE deleted_at IS NULL \
         GROUP BY 1, 2, 3, 4 ORDER BY 1, 2, 3, 4",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn reconciliation(
    year: &FictionalYear,
    pool: &PgPool,
    is_paired: bool,
) -> GetReconciliationResponse {
    let use_case = GetReconciliationUseCase::new(
        access(pool),
        Arc::new(PostgresEntryRepository::new(pool.clone())),
        Arc::new(PostgresTransferRepository::new(pool.clone())),
    );
    let request = GetReconciliationRequest {
        company_book_id: year.business.book.id(),
        personal_book_id: year.personal.book.id(),
        year: 2025,
        is_paired,
        page: PageRequest::default(),
    };
    use_case.handle(&year.owner, request).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_year_reconciles_like_the_hand_calculated_table(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let unpaired = reconciliation(&year, &pool, false).await;
    let cents = |totals: &[ReconciliationTotal], group: EntryGroup, is_paired: bool| -> i64 {
        let found = totals
            .iter()
            .find(|total| total.group == group && total.is_paired == is_paired);
        found.map_or(0, |total| total.cents)
    };
    for row in expected_table("Reconciliation, 2025", 0) {
        let group = match row[0] {
            "Retiradas" => EntryGroup::Withdrawal,
            _ => EntryGroup::Contribution,
        };
        let paired = cents(&unpaired.totals, group, true);
        let alone = cents(&unpaired.totals, group, false);
        assert_eq!(
            [paired + alone, paired, alone],
            [row[1], row[2], row[3]].map(reais)
        );
    }
    assert_eq!(unpaired.meta.total, 2);
    assert_eq!(reconciliation(&year, &pool, true).await.data.len(), 5);

    let ids: Vec<Uuid> = unpaired
        .data
        .iter()
        .map(|item| item.entry.entry.id())
        .collect();
    assert_eq!(ids, ["PJ-015", "PJ-074"].map(|id| year.entry_id(id)));
    assert!(unpaired.data[0].suggestions.is_empty());
    let imported = &unpaired.data[1];
    let suggested: Vec<Uuid> = imported
        .suggestions
        .iter()
        .map(|details| details.entry.id())
        .collect();
    assert_eq!(suggested, [year.entry_id("PF-056")]);

    let before = totals(&pool).await;
    let entries = [&imported.entry, &imported.suggestions[0]].map(|details| chosen(&details.entry));
    PairEntriesUseCase::new(desk(&pool))
        .handle(&year.owner, PairEntriesRequest { entries })
        .await
        .unwrap();
    assert_eq!(totals(&pool).await, before);
    let after = reconciliation(&year, &pool, false).await;
    assert_eq!(cents(&after.totals, EntryGroup::Withdrawal, false), 0);
    assert_eq!(
        cents(&after.totals, EntryGroup::Withdrawal, true),
        1_875_050
    );
}

#[sqlx::test(migrations = false)]
async fn repeating_the_actions_of_the_year_gives_the_same_totals(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let before = totals(&pool).await;
    let desk = desk(&pool);
    let workspace_id = year.owner.workspace_id();
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.transfers ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(ids.len(), 18);
    let repository = PostgresTransferRepository::new(pool.clone());
    let new_side = |entry: &Entry| NewSide {
        book_id: entry.book_id(),
        fields: SideFields {
            category_id: entry.data().category_id,
            subcategory_id: entry.data().subcategory_id,
            account_id: None,
        },
    };
    for id in ids {
        let entries = repository.entries_of(workspace_id, &[id]).await.unwrap();
        let old = Transfer::restore(id, entries).unwrap();
        let request = RemoveTransferRequest {
            id,
            version: old.version(),
        };
        let removal = RemoveTransferUseCase::new(desk.clone());
        removal.handle(&year.owner, request).await.unwrap();
        let data = old.receiver().data().clone();
        let receiver = new_side(old.receiver());
        let sender = old.sender().map(new_side);
        if let Some(expense) = old.expense() {
            let request = RegisterPersonalMoneyRequest {
                action_id: Uuid::now_v7(),
                book_id: receiver.book_id,
                date: data.date,
                amount: data.amount,
                status: data.status,
                description: data.description,
                note: None,
                expense: new_side(expense).fields,
                receiver: receiver.fields,
                sender,
            };
            let action = RegisterPersonalMoneyUseCase::new(desk.clone());
            action.handle(&year.owner, request).await.unwrap();
        } else {
            let request = RegisterTransferRequest {
                action_id: Uuid::now_v7(),
                date: data.date,
                amount: data.amount,
                status: data.status,
                description: data.description,
                sender: sender.unwrap(),
                receiver,
            };
            let action = RegisterTransferUseCase::new(desk.clone());
            action.handle(&year.owner, request).await.unwrap();
        }
    }
    assert_eq!(totals(&pool).await, before);
}
