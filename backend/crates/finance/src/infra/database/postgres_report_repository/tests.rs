use shared_kernel::OutboxEvent;

use super::*;
use crate::application::audit::{self, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{Entry, EntryData};
use crate::enterprise::value_objects::EntryStatus;
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::{Catalog, cents, migrated, owner};

struct Scene {
    repository: PostgresReportRepository,
    workspace_id: Uuid,
    catalog: Catalog,
    event: OutboxEvent,
}

async fn scene(pool: &PgPool) -> Scene {
    migrated(pool).await;
    let ana = owner(Uuid::now_v7());
    let entity = FinanceEntity::OpeningBalance;
    Scene {
        repository: PostgresReportRepository::new(pool.clone()),
        workspace_id: ana.workspace_id(),
        catalog: Catalog::stored(pool, ana.workspace_id()).await,
        event: audit::created(&ana, entity, Uuid::now_v7(), vec![]).unwrap(),
    }
}

impl Scene {
    fn opening(&self, workspace_id: Uuid, year: i32, amount_cents: i64) -> OpeningBalance {
        let data = OpeningBalanceData { year, amount_cents };
        OpeningBalance::new(workspace_id, self.catalog.book.book_id, data).unwrap()
    }

    fn next(&self) -> OutboxEvent {
        OutboxEvent {
            id: Uuid::now_v7(),
            ..self.event.clone()
        }
    }
}

fn changed(opening: &OpeningBalance, workspace_id: Uuid, amount_cents: i64) -> OpeningBalance {
    let data = OpeningBalanceData {
        amount_cents,
        ..opening.data().clone()
    };
    let version = opening.version() + 1;
    let [id, book_id] = [opening.id(), opening.book_id()];
    OpeningBalance::restore(id, workspace_id, book_id, data, version, false)
}

async fn events(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn another_workspace_cannot_read_change_or_remove_anything(pool: PgPool) {
    let scene = scene(&pool).await;
    let opening = scene.opening(scene.workspace_id, 2025, 10);
    let repository = &scene.repository;
    repository
        .create_opening(&opening, &scene.next())
        .await
        .unwrap();
    let ana = owner(scene.workspace_id);
    let entry = Entry::new(&scene.catalog.book, scene.catalog.entry(EntryGroup::Income)).unwrap();
    PostgresEntryRepository::new(pool.clone())
        .save(&EntryBatch::new(&ana).create([entry]))
        .await
        .unwrap();
    let before = events(&pool).await;

    let other = Uuid::now_v7();
    let book_id = scene.catalog.book.book_id;
    let seen = repository.results(other, book_id).await.unwrap();
    assert!(!seen.has_entries && seen.totals.is_empty() && seen.opening_balances.is_empty());
    let foreign = changed(&opening, other, 99);
    let intruder = scene.opening(other, 2024, 1);
    for refused in [
        repository.create_opening(&intruder, &scene.next()).await,
        repository
            .update_opening(&foreign, &foreign, &scene.next())
            .await,
        repository.remove_opening(&foreign, &scene.next()).await,
    ] {
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    }
    assert_eq!(events(&pool).await, before);
    let own = repository
        .results(scene.workspace_id, book_id)
        .await
        .unwrap();
    assert!(own.has_entries);
    assert!(own.opening_balances == [opening]);
}

#[sqlx::test(migrations = false)]
async fn two_people_at_once_type_change_and_remove_only_once(pool: PgPool) {
    let scene = scene(&pool).await;
    let repository = &scene.repository;
    let [first, second] = [10, 20].map(|cents| scene.opening(scene.workspace_id, 2025, cents));
    let [event, other_event] = [scene.next(), scene.next()];
    let (one, two) = tokio::join!(
        repository.create_opening(&first, &event),
        repository.create_opening(&second, &other_event),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let stored = if one.is_ok() { first } else { second };

    let after = changed(&stored, scene.workspace_id, 30);
    let [event, other_event] = [scene.next(), scene.next()];
    let (one, two) = tokio::join!(
        repository.update_opening(&stored, &after, &event),
        repository.remove_opening(&stored, &other_event),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    assert_eq!(events(&pool).await, 2);

    let stored = scene.opening(scene.workspace_id, 2026, 1);
    repository
        .create_opening(&stored, &scene.next())
        .await
        .unwrap();
    let [first, second] = [2, 3].map(|cents| changed(&stored, scene.workspace_id, cents));
    let [event, other_event] = [scene.next(), scene.next()];
    let (one, two) = tokio::join!(
        repository.update_opening(&stored, &first, &event),
        repository.update_opening(&stored, &second, &other_event),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    assert_eq!(events(&pool).await, 4);
}

#[sqlx::test(migrations = false)]
async fn a_removed_book_takes_no_opening_balance(pool: PgPool) {
    let scene = scene(&pool).await;
    sqlx::query("UPDATE finance.books SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let opening = scene.opening(scene.workspace_id, 2025, 10);
    let refused = scene
        .repository
        .create_opening(&opening, &scene.next())
        .await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(events(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn cancelled_and_removed_entries_are_not_in_the_totals(pool: PgPool) {
    let scene = scene(&pool).await;
    let ana = owner(scene.workspace_id);
    let entries = PostgresEntryRepository::new(pool.clone());
    let entry = |amount, status| {
        let data = EntryData {
            amount: cents(amount),
            status,
            ..scene.catalog.entry(EntryGroup::Expense)
        };
        Entry::new(&scene.catalog.book, data).unwrap()
    };
    let results = async || {
        let book_id = scene.catalog.book.book_id;
        let results = scene.repository.results(scene.workspace_id, book_id).await;
        results.unwrap()
    };
    let cancelled = entry(1, EntryStatus::Cancelled);
    entries
        .save(&EntryBatch::new(&ana).create([cancelled]))
        .await
        .unwrap();
    let only_cancelled = results().await;
    assert!(only_cancelled.has_entries);
    assert!(only_cancelled.totals.is_empty());

    let removed = entry(1_000, EntryStatus::Settled);
    let kept = [
        entry(20, EntryStatus::Settled),
        entry(300, EntryStatus::Pending),
        removed.clone(),
    ];
    entries
        .save(&EntryBatch::new(&ana).create(kept))
        .await
        .unwrap();
    entries
        .save(&EntryBatch::new(&ana).remove(removed))
        .await
        .unwrap();
    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let results = results().await;
    let expected = Totals {
        counted: 320,
        settled: 20,
    };
    assert_eq!(results.totals.len(), 1);
    assert_eq!(results.totals[0].totals, expected);
    assert_eq!(results.totals[0].category_name, "Categoria expense");
}
