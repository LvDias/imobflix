use std::time::{Duration, Instant};

use sqlx::PgPool;
use uuid::Uuid;

use super::desk::Desk;
use super::tables::month;
use crate::enterprise::value_objects::{BookKind, EntryGroup};
use crate::test_support::{Catalog, insert_book, insert_catalog, migrated, owner};

const ENTRIES: i64 = 20_000;
// Only an alarm: criterion 91 is proved by measure.py on Compose with the production build, not here.
const ALARM: Duration = Duration::from_secs(5);

async fn fastest<T>(mut call: impl AsyncFnMut() -> T) -> Duration {
    let mut times = Vec::new();
    for _ in 0..10 {
        let start = Instant::now();
        call().await;
        times.push(start.elapsed());
    }
    times.into_iter().min().unwrap()
}

#[sqlx::test(migrations = false)]
async fn reading_a_book_with_20_000_entries_never_becomes_drastically_slow(pool: PgPool) {
    migrated(&pool).await;
    let owner = owner(Uuid::now_v7());
    let workspace_id = owner.workspace_id();
    let book = insert_book(&pool, workspace_id, "Empresa", BookKind::Business).await;
    let catalog = Catalog::for_book(workspace_id, book.id());
    insert_catalog(&pool, &catalog.book).await.unwrap();
    for (remainder, group) in [(0, EntryGroup::Income), (1, EntryGroup::Expense)] {
        sqlx::query(
            "INSERT INTO finance.entries (id, workspace_id, book_id, entry_group, category_id, \
             entry_date, description, payment_method, amount_cents, status, frequency, origin, \
             version) \
             SELECT gen_random_uuid(), $1, $2, $3, $4, date '2025-01-01' + (n % 365)::int, \
             'Lançamento inventado ' || n, 'pix', 1000 + n, 'settled', 'once', 'manual', 1 \
             FROM generate_series(1, $5) AS n WHERE n % 2 = $6",
        )
        .bind(workspace_id)
        .bind(book.id())
        .bind(group.as_str())
        .bind(catalog.category(group))
        .bind(ENTRIES)
        .bind(remainder)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("ANALYZE finance.entries")
        .execute(&pool)
        .await
        .unwrap();

    let desk = Desk::new(&pool, owner);
    let book_id = book.id();
    let listed = desk.list(book_id, None, vec![]).await;
    assert_eq!(listed.meta.total, 20_000);
    let year = desk.summary(book_id, month(12)).await.year;
    assert_eq!(year.group(EntryGroup::Income).counted, 110_010_000);
    assert_eq!(year.group(EntryGroup::Expense).counted, 110_000_000);

    let summary = fastest(async || desk.summary(book_id, month(12)).await).await;
    let cash_flow = fastest(async || desk.cash_flow(book_id, 2025).await).await;
    let list = fastest(async || desk.list(book_id, None, vec![]).await).await;
    println!("summary {summary:?}, cash flow {cash_flow:?}, list {list:?}");
    assert!(
        summary.max(cash_flow).max(list) < ALARM,
        "summary {summary:?}, cash flow {cash_flow:?}, list {list:?}"
    );
}
