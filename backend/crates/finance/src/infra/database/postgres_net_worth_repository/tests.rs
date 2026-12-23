use time::macros::date;

use super::*;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{BookCatalog, Category, CategoryData, Entry, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::fictional_year::TODAY;
use crate::test_support::{cents, entry_data, insert_book, insert_catalog, migrated, owner};

#[sqlx::test(migrations = false)]
async fn a_redemption_lowers_only_its_risk_and_only_what_is_settled_until_today(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let workspace_id = ana.workspace_id();
    let book = insert_book(&pool, workspace_id, "Pessoal", BookKind::Personal).await;
    let category = |group: EntryGroup, risk: Risk| {
        let data = CategoryData {
            name: format!("{} {}", group.as_str(), risk.as_str()),
            group,
            risk: Some(risk),
            external_reference: None,
        };
        Category::new(workspace_id, book.id(), data).unwrap()
    };
    let catalog = BookCatalog {
        workspace_id,
        book_id: book.id(),
        categories: Risk::ALL
            .iter()
            .flat_map(|risk| {
                [EntryGroup::Investment, EntryGroup::Redemption].map(|group| category(group, *risk))
            })
            .collect(),
        subcategories: vec![],
        accounts: vec![],
        cards: vec![],
    };
    insert_catalog(&pool, &catalog).await.unwrap();
    let entry = |date, group, risk, amount, status| {
        let found = catalog
            .categories
            .iter()
            .find(|category| category.data().group == group && category.data().risk == Some(risk))
            .unwrap();
        let data = EntryData {
            date,
            amount: cents(amount),
            status,
            ..entry_data(found.id())
        };
        Entry::new(&catalog, data).unwrap()
    };
    let save = async |entries: Vec<Entry>| {
        PostgresEntryRepository::new(pool.clone())
            .save(&EntryBatch::new(&ana).create(entries))
            .await
            .unwrap();
    };
    let investments = async |today| {
        PostgresNetWorthRepository::new(pool.clone())
            .net_worth(workspace_id, book.id(), today)
            .await
            .unwrap()
            .investments
    };
    let (investment, redemption) = (EntryGroup::Investment, EntryGroup::Redemption);
    let (settled, pending) = (EntryStatus::Settled, EntryStatus::Pending);
    save(vec![
        entry(
            date!(2025 - 11 - 12),
            investment,
            Risk::Low,
            200_000,
            settled,
        ),
        entry(
            date!(2025 - 11 - 13),
            investment,
            Risk::High,
            100_000,
            settled,
        ),
        entry(
            date!(2025 - 12 - 05),
            redemption,
            Risk::Low,
            50_000,
            settled,
        ),
    ])
    .await;
    assert_eq!(investments(TODAY).await, 250_000);
    assert_eq!(investments(date!(2025 - 12 - 04)).await, 300_000);

    save(vec![
        entry(TODAY, redemption, Risk::High, 130_000, settled),
        entry(
            date!(2026 - 01 - 16),
            redemption,
            Risk::Low,
            70_000,
            settled,
        ),
        entry(TODAY, redemption, Risk::Low, 80_000, pending),
        entry(
            TODAY,
            investment,
            Risk::Medium,
            90_000,
            EntryStatus::Cancelled,
        ),
    ])
    .await;
    assert_eq!(investments(TODAY).await, 150_000);
    assert_eq!(investments(date!(2026 - 01 - 16)).await, 80_000);

    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(investments(TODAY).await, 150_000);
}
