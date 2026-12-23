use super::*;
use crate::application::audit::{self, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{CatalogRepository, EntryRepository};
use crate::enterprise::entities::{Category, CategoryData, Entry, EntryData};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus};
use crate::infra::database::{PostgresCatalogRepository, PostgresEntryRepository};
use crate::test_support::{Catalog, cents, migrated, owner};

struct Scene {
    repository: PostgresBudgetRepository,
    workspace_id: Uuid,
    catalog: Catalog,
}

async fn scene(pool: &PgPool) -> Scene {
    migrated(pool).await;
    let workspace_id = Uuid::now_v7();
    Scene {
        repository: PostgresBudgetRepository::new(pool.clone()),
        workspace_id,
        catalog: Catalog::stored(pool, workspace_id).await,
    }
}

fn month(number: u8) -> Month {
    Month::new(2026, number).unwrap()
}

fn event() -> OutboxEvent {
    let ana = owner(Uuid::now_v7());
    audit::created(&ana, FinanceEntity::Budget, Uuid::now_v7(), vec![]).unwrap()
}

impl Scene {
    fn budget(&self, workspace_id: Uuid, group: EntryGroup, amount: i64) -> Budget {
        let data = BudgetData {
            category_id: self.catalog.category(group),
            external_reference: Some("Linha 7".into()),
            amounts: [(month(1), Some(cents(amount)))].into(),
        };
        Budget::new(workspace_id, self.catalog.book.book_id, data).unwrap()
    }

    async fn list(&self, workspace_id: Uuid) -> Vec<Budget> {
        let book_id = self.catalog.book.book_id;
        self.repository.list(workspace_id, book_id).await.unwrap()
    }
}

async fn events(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn another_workspace_cannot_read_change_or_create_anything(pool: PgPool) {
    let scene = scene(&pool).await;
    let budget = scene.budget(scene.workspace_id, EntryGroup::Expense, 10);
    scene.repository.create(&budget, &event()).await.unwrap();

    let other = Uuid::now_v7();
    assert!(scene.list(other).await.is_empty());
    let book_id = scene.catalog.book.book_id;
    let spending = scene.repository.spending(other, book_id, month(1)).await;
    assert!(spending.unwrap().is_empty());
    let intruder = scene.budget(other, EntryGroup::Expense, 1);
    let foreign = Budget::restore(
        budget.id(),
        other,
        book_id,
        budget.data().clone(),
        budget.version(),
        false,
    );
    let own_book = Catalog::stored(&pool, other).await.book.book_id;
    let foreign_category = Budget::new(other, own_book, budget.data().clone()).unwrap();
    for refused in [
        scene.repository.create(&intruder, &event()).await,
        scene.repository.create(&foreign_category, &event()).await,
        scene.repository.update(&foreign, &foreign, &event()).await,
    ] {
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    }
    assert_eq!(scene.list(scene.workspace_id).await, [budget]);
    assert_eq!(events(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_people_at_once_create_and_change_only_once(pool: PgPool) {
    let scene = scene(&pool).await;
    let repository = &scene.repository;
    let [first, second] =
        [10, 20].map(|amount| scene.budget(scene.workspace_id, EntryGroup::Expense, amount));
    let [event_one, event_two] = [event(), event()];
    let (one, two) = tokio::join!(
        repository.create(&first, &event_one),
        repository.create(&second, &event_two),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let stored = if one.is_ok() { first } else { second };
    assert!(scene.list(scene.workspace_id).await == std::slice::from_ref(&stored));

    let starting = stored.data().clone().starting(month(3), cents(30));
    let longer = stored.changed(starting).unwrap();
    let ended = stored.data().clone().ended(month(2));
    let ended = stored.changed(ended).unwrap();
    let [event_one, event_two] = [event(), event()];
    let (one, two) = tokio::join!(
        repository.update(&stored, &longer, &event_one),
        repository.update(&stored, &ended, &event_two),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let stored = if one.is_ok() { longer } else { ended };
    assert!(scene.list(scene.workspace_id).await == std::slice::from_ref(&stored));

    let nothing = stored.data().clone().ended(month(1));
    let nothing = stored.changed(nothing).unwrap();
    repository
        .update(&stored, &nothing, &event())
        .await
        .unwrap();
    let stored = scene.list(scene.workspace_id).await;
    assert!(stored == [nothing] && stored[0].data().amounts.is_empty());
    assert_eq!(events(&pool).await, 3);
}

#[sqlx::test(migrations = false)]
async fn a_removed_book_or_category_and_another_group_take_no_budget(pool: PgPool) {
    let scene = scene(&pool).await;
    let income = scene.budget(scene.workspace_id, EntryGroup::Income, 10);
    let budget = scene.budget(scene.workspace_id, EntryGroup::Expense, 10);
    let refused = async |budget: &Budget| {
        let refused = scene.repository.create(budget, &event()).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    };
    refused(&income).await;
    for table in ["categories", "books"] {
        let removal = |value: &str| {
            sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                "UPDATE finance.{table} SET deleted_at = {value}"
            )))
        };
        removal("now()").execute(&pool).await.unwrap();
        refused(&budget).await;
        removal("NULL").execute(&pool).await.unwrap();
    }
    assert_eq!(events(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_category_with_a_goal_keeps_its_group_even_after_the_goal_ends(pool: PgPool) {
    let scene = scene(&pool).await;
    let budget = scene.budget(scene.workspace_id, EntryGroup::Expense, 10);
    scene.repository.create(&budget, &event()).await.unwrap();
    let ended = budget
        .changed(budget.data().clone().ended(month(1)))
        .unwrap();
    scene
        .repository
        .update(&budget, &ended, &event())
        .await
        .unwrap();
    let category_id = scene.catalog.category(EntryGroup::Expense);
    let category = scene.catalog.book.category(category_id).unwrap();
    let data = CategoryData {
        group: EntryGroup::Income,
        ..category.data().clone()
    };
    let changed = Category::restore(
        category_id,
        scene.workspace_id,
        category.book_id(),
        data,
        2,
        false,
    );
    let today = month(1).first_day();
    let refused = PostgresCatalogRepository::new(pool.clone())
        .update(category, &changed, today, &event())
        .await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
}

#[sqlx::test(migrations = false)]
async fn the_spending_of_a_month_has_only_its_counted_expenses(pool: PgPool) {
    let scene = scene(&pool).await;
    let ana = owner(scene.workspace_id);
    let entries = PostgresEntryRepository::new(pool.clone());
    let entry = |date, amount, status, group| {
        let data = EntryData {
            date,
            amount: cents(amount),
            status,
            ..scene.catalog.entry(group)
        };
        Entry::new(&scene.catalog.book, data).unwrap()
    };
    let [first, last] = [month(2).first_day(), month(2).last_day()];
    let removed = entry(first, 1_000_000, EntryStatus::Settled, EntryGroup::Expense);
    let expense = EntryGroup::Expense;
    let kept = [
        entry(first, 1, EntryStatus::Settled, expense),
        entry(last, 20, EntryStatus::Pending, expense),
        entry(last, 300, EntryStatus::Cancelled, expense),
        entry(month(1).last_day(), 4_000, EntryStatus::Settled, expense),
        entry(month(3).first_day(), 50_000, EntryStatus::Settled, expense),
        entry(first, 600_000, EntryStatus::Settled, EntryGroup::Withdrawal),
        removed.clone(),
    ];
    let batch = EntryBatch::new(&ana).create(kept);
    entries.save(&batch).await.unwrap();
    let batch = EntryBatch::new(&ana).remove(removed);
    entries.save(&batch).await.unwrap();
    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();

    let book_id = scene.catalog.book.book_id;
    let spending = scene
        .repository
        .spending(scene.workspace_id, book_id, month(2))
        .await
        .unwrap();
    let expected = CategorySpending {
        category_id: scene.catalog.category(expense),
        name: "Categoria expense".into(),
        is_category_removed: true,
        totals: Totals {
            counted: 21,
            settled: 1,
        },
    };
    assert_eq!(spending, [expected]);
}

#[sqlx::test(migrations = false)]
async fn a_removed_category_lets_its_goal_end_but_never_start_again(pool: PgPool) {
    let scene = scene(&pool).await;
    let budget = scene.budget(scene.workspace_id, EntryGroup::Expense, 10);
    scene.repository.create(&budget, &event()).await.unwrap();
    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let ended = budget.data().clone().ended(month(2));
    let ended = budget.changed(ended).unwrap();
    scene
        .repository
        .update(&budget, &ended, &event())
        .await
        .unwrap();
    let again = ended.data().clone().starting(month(3), cents(5));
    let again = ended.changed(again).unwrap();
    let refused = scene
        .repository
        .define_again(&ended, &again, &event())
        .await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert!(scene.list(scene.workspace_id).await == [ended]);
    assert_eq!(events(&pool).await, 2);
}
