use std::time::{Duration, Instant};

use shared_kernel::clock;
use sqlx::AssertSqlSafe;

use super::*;
use crate::enterprise::value_objects::BookKind;
use crate::test_support::{Catalog, insert_book, insert_catalog, migrated, owner};

const ENTRIES: i64 = 100_000;

async fn fastest<T>(mut call: impl AsyncFnMut() -> T) -> Duration {
    let mut times = Vec::new();
    for _ in 0..10 {
        let start = Instant::now();
        call().await;
        times.push(start.elapsed());
    }
    times.into_iter().min().unwrap()
}

/// One account with every entry, and the balance typed in the middle: half is added, and half is looked at for what changed.
#[ignore = "a measure, to read: cargo test -p finance --release measure_the_balances -- --ignored --nocapture"]
#[sqlx::test(migrations = false)]
async fn measure_the_balances_with_100_000_entries(pool: PgPool) {
    migrated(&pool).await;
    let workspace_id = owner(Uuid::now_v7()).workspace_id();
    let book = insert_book(&pool, workspace_id, "Empresa", BookKind::Business).await;
    let catalog = Catalog::for_book(workspace_id, book.id());
    insert_catalog(&pool, &catalog.book).await.unwrap();
    let (book_id, account) = (book.id(), catalog.account);
    sqlx::query(
        "INSERT INTO finance.entries (id, workspace_id, book_id, account_id, entry_group, \
         category_id, entry_date, description, payment_method, amount_cents, status, frequency, \
         origin, version) SELECT gen_random_uuid(), $1, $2, $3, 'income', $4, \
         date '2025-01-01' + (n % 700)::int, 'Lançamento inventado ' || n, 'pix', 1000 + n, \
         'settled', 'once', 'manual', 1 FROM generate_series(1, $5) AS n",
    )
    .bind(workspace_id)
    .bind(book_id)
    .bind(account)
    .bind(catalog.category(EntryGroup::Income))
    .bind(ENTRIES)
    .execute(&pool)
    .await
    .unwrap();
    let index = "CREATE INDEX measured_idx ON finance.entries (account_id, entry_date) \
                 WHERE account_id IS NOT NULL";
    let start = Instant::now();
    sqlx::query(index).execute(&pool).await.unwrap();
    println!(
        "the index of the migration, made again: {:?}",
        start.elapsed()
    );
    sqlx::raw_sql("DROP INDEX finance.measured_idx; ANALYZE finance.entries")
        .execute(&pool)
        .await
        .unwrap();
    let today = clock::business_date(clock::now());
    let typed_on = Date::from_calendar_date(2025, time::Month::December, 17).unwrap();
    let typed = |date, amount_cents| {
        let data = AccountBalanceData {
            account_id: account,
            date,
            amount_cents,
        };
        AccountBalance::new(workspace_id, book_id, data).unwrap()
    };
    sqlx::query(
        "INSERT INTO finance.account_balances \
         (id, workspace_id, book_id, account_id, balance_on, amount_cents, version) \
         VALUES ($1, $2, $3, $4, $5, 0, 1)",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(book_id)
    .bind(account)
    .bind(typed_on)
    .execute(&pool)
    .await
    .unwrap();

    let repository = PostgresAccountBalanceRepository::new(pool.clone());
    let read = async || repository.positions(workspace_id, book_id, today).await;
    let (_, found) = read().await.unwrap();
    assert!(found[0].movement.entries_in > 0);
    assert_eq!(found[0].changed_before, 0);
    println!("the section: {:?}", fastest(read).await);
    let stated = typed(today, 1);
    let check = async || repository.compare(&stated).await;
    assert!(check().await.unwrap().is_some());
    println!("the check: {:?}", fastest(check).await);

    let plan: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {POSITIONS}"
    )))
    .bind(workspace_id)
    .bind(book_id)
    .bind(today)
    .bind(groups_that_bring_money())
    .bind(today)
    .bind(None::<Uuid>)
    .fetch_all(&pool)
    .await
    .unwrap();
    println!("{}\n", plan.join("\n"));
    let plan: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {CANDIDATES}"
    )))
    .bind(workspace_id)
    .bind(book_id)
    .bind(today)
    .bind(groups_that_bring_money())
    .bind(account)
    .bind(1_i64)
    .bind(typed_on)
    .bind(clock::now())
    .bind(CANDIDATES_SHOWN)
    .fetch_all(&pool)
    .await
    .unwrap();
    println!("{}", plan.join("\n"));
}
