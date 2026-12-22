use time::macros::date;

use super::*;
use crate::application::audit::{self, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{Entry, EntryData};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::{Catalog, cents, migrated, owner};

const WINDOW: ReserveWindow = ReserveWindow {
    today: date!(2026 - 01 - 15),
};

fn event() -> OutboxEvent {
    let ana = owner(Uuid::now_v7());
    audit::created(&ana, FinanceEntity::ReserveGoal, Uuid::now_v7(), vec![]).unwrap()
}

fn goal(workspace_id: Uuid, book_id: Uuid, months: i32) -> ReserveGoal {
    ReserveGoal::new(workspace_id, book_id, ReserveGoalData { months }).unwrap()
}

async fn events(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn another_workspace_cannot_read_or_change_the_goal_nor_a_removed_book_take_one(
    pool: PgPool,
) {
    migrated(&pool).await;
    let workspace_id = Uuid::now_v7();
    let book_id = Catalog::stored(&pool, workspace_id).await.book.book_id;
    let repository = PostgresReserveRepository::new(pool.clone());
    let stored = goal(workspace_id, book_id, 3);
    let conflict = |refused| assert!(matches!(refused, Err(UseCaseError::Conflict(_))));

    let other = Uuid::now_v7();
    let intruder = goal(other, book_id, 4);
    conflict(repository.create_goal(&intruder, &event()).await);
    repository.create_goal(&stored, &event()).await.unwrap();
    assert!(repository.goal(other, book_id).await.unwrap().is_none());
    let data = ReserveGoalData { months: 9 };
    let foreign = ReserveGoal::restore(stored.id(), other, book_id, data, 1, false);
    conflict(repository.update_goal(&foreign, &foreign, &event()).await);
    let read = repository.goal(workspace_id, book_id).await.unwrap();
    assert_eq!(read, Some(stored.clone()));

    sqlx::query("UPDATE finance.books SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    conflict(repository.update_goal(&stored, &stored, &event()).await);
    assert_eq!(events(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_people_at_once_set_the_goal_only_once(pool: PgPool) {
    migrated(&pool).await;
    let workspace_id = Uuid::now_v7();
    let book_id = Catalog::stored(&pool, workspace_id).await.book.book_id;
    let repository = PostgresReserveRepository::new(pool.clone());
    let [first, second] = [3, 4].map(|months| goal(workspace_id, book_id, months));
    let [event_one, event_two] = [event(), event()];
    let (one, two) = tokio::join!(
        repository.create_goal(&first, &event_one),
        repository.create_goal(&second, &event_two),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let stored = if one.is_ok() { first } else { second };
    let [first, second] = [5, 7].map(|months| {
        let data = ReserveGoalData { months };
        ReserveGoal::restore(stored.id(), workspace_id, book_id, data, 2, false)
    });
    let [event_one, event_two] = [event(), event()];
    let (one, two) = tokio::join!(
        repository.update_goal(&stored, &first, &event_one),
        repository.update_goal(&stored, &second, &event_two),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    assert_eq!(events(&pool).await, 2);
}

#[sqlx::test(migrations = false)]
async fn only_settled_low_risk_up_to_today_and_the_counted_expenses_of_the_window_count(
    pool: PgPool,
) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let workspace_id = ana.workspace_id();
    let catalog = Catalog::stored(&pool, workspace_id).await;
    let entry = |date, amount, status, group| {
        let data = EntryData {
            date,
            amount: cents(amount),
            status,
            ..catalog.entry(group)
        };
        Entry::new(&catalog.book, data).unwrap()
    };
    let [invested, redeemed] = [EntryGroup::Investment, EntryGroup::Redemption];
    let expense = EntryGroup::Expense;
    let [settled, pending] = [EntryStatus::Settled, EntryStatus::Pending];
    let removed = entry(date!(2020 - 01 - 01), 9_000_000, settled, expense);
    let entries = [
        entry(date!(2026 - 01 - 15), 100, settled, invested),
        entry(date!(2026 - 01 - 16), 1_000, settled, invested),
        entry(date!(2026 - 01 - 01), 2_000, pending, invested),
        entry(date!(2026 - 01 - 15), 30, settled, redeemed),
        entry(date!(2026 - 01 - 16), 4_000, settled, redeemed),
        entry(date!(2026 - 01 - 01), 5_000, pending, redeemed),
        entry(date!(2024 - 12 - 31), 10_000, settled, expense),
        entry(date!(2025 - 01 - 01), 7, settled, expense),
        entry(date!(2025 - 12 - 31), 80, pending, expense),
        entry(date!(2026 - 01 - 01), 20_000, settled, expense),
        entry(date!(2020 - 02 - 01), 5, EntryStatus::Cancelled, expense),
        removed.clone(),
    ];
    let repository = PostgresEntryRepository::new(pool.clone());
    let batch = EntryBatch::new(&ana).create(entries);
    repository.save(&batch).await.unwrap();
    let batch = EntryBatch::new(&ana).remove(removed);
    repository.save(&batch).await.unwrap();

    let reserves = PostgresReserveRepository::new(pool.clone());
    let book_id = catalog.book.book_id;
    let read = async |workspace_id| {
        let movements = reserves.movements(workspace_id, book_id, WINDOW).await;
        movements.unwrap()
    };
    let movements = read(workspace_id).await;
    assert_eq!([movements.invested, movements.redeemed], [100, 30]);
    assert_eq!(movements.expenses_in_window, 87);
    assert_eq!(movements.first_expense, Some(date!(2024 - 12 - 31)));

    sqlx::query("UPDATE finance.categories SET risk = 'medium' WHERE risk = 'low'")
        .execute(&pool)
        .await
        .unwrap();
    let movements = read(workspace_id).await;
    assert_eq!([movements.invested, movements.redeemed], [0, 0]);

    let foreign = read(Uuid::now_v7()).await;
    assert_eq!([foreign.expenses_in_window, foreign.invested], [0, 0]);
    assert_eq!(foreign.first_expense, None);
}
