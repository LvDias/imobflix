use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use time::Date;
use time::macros::date;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::EntryRepository;
use crate::application::usecases::reserve::get::{GetReserveRequest, GetReserveUseCase};
use crate::context::FinanceContext;
use crate::enterprise::entities::{
    Book, BookCatalog, Category, CategoryData, Entry, EntryData, Reserve,
};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus, MissingTarget, Risk};
use crate::infra::database::{PostgresEntryRepository, PostgresReserveRepository};
use crate::test_support::fictional_year::{FictionalYear, TODAY, expected_table, reais};
use crate::test_support::{
    Catalog, actor, cents, entry_data, grant, insert_book, insert_catalog, member, migrated, owner,
};

async fn send(
    app: &Router,
    who: &Actor,
    method: &str,
    book: &Book,
    body: Option<Value>,
) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(format!("/finance/books/{}/reserve", book.id()))
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let app = app.clone().layer(Extension(who.clone()));
    let response = app.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn context(pool: &PgPool) -> FinanceContext {
    let members = Arc::new(InMemoryFinanceMembers::default());
    FinanceContext::new(pool.clone(), members)
}

async fn reserve(pool: &PgPool, who: &Actor, book: &Book, today: Date) -> Reserve {
    let reserves = Arc::new(PostgresReserveRepository::new(pool.clone()));
    let use_case = GetReserveUseCase::new(context(pool).book_access(), reserves);
    let request = GetReserveRequest {
        book_id: book.id(),
        today,
    };
    use_case.handle(who, request).await.unwrap().data
}

#[sqlx::test(migrations = false)]
async fn the_reserve_matches_the_table_of_the_fictional_year(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    for row in expected_table("Rule 9: reserve, 6 months", 0) {
        let book = match row[0] {
            "PJ" => &year.business.book,
            _ => &year.personal.book,
        };
        let reserve = reserve(&pool, &year.owner, book, TODAY).await;
        let target = reserve.target.unwrap();
        assert_eq!((reserve.months, target.complete_months), (6, 12));
        assert_eq!(target.average_expense, reais(row[2]), "{row:?}");
        assert_eq!(target.amount, reais(row[3]), "{row:?}");
        assert_eq!(reserve.saved, reais(row[4]), "{row:?}");
        let percentage = target.percentage.to_string().replace('.', ",");
        assert_eq!(format!("{percentage}%"), row[5], "{row:?}");
    }
}

fn catalog(workspace_id: Uuid, book_id: Uuid) -> BookCatalog {
    let category = |name: &str, group, risk| {
        let data = CategoryData {
            name: name.into(),
            group,
            risk,
            external_reference: None,
        };
        Category::new(workspace_id, book_id, data).unwrap()
    };
    BookCatalog {
        categories: vec![
            category("Trabalho", EntryGroup::Income, None),
            category("Baixo risco", EntryGroup::Investment, Some(Risk::Low)),
            category("Alto risco", EntryGroup::Investment, Some(Risk::High)),
            category("Resgate baixo", EntryGroup::Redemption, Some(Risk::Low)),
            category("Resgate alto", EntryGroup::Redemption, Some(Risk::High)),
            category("Essencial", EntryGroup::Expense, None),
        ],
        ..Catalog::for_book(workspace_id, book_id).book
    }
}

async fn save(
    pool: &PgPool,
    who: &Actor,
    catalog: &BookCatalog,
    entries: &[(Date, usize, i64, EntryStatus)],
) {
    let entries: Vec<Entry> = entries
        .iter()
        .map(|(date, category, amount, status)| {
            let data = EntryData {
                date: *date,
                amount: cents(*amount),
                status: *status,
                ..entry_data(catalog.categories[*category].id())
            };
            Entry::new(catalog, data).unwrap()
        })
        .collect();
    PostgresEntryRepository::new(pool.clone())
        .save(&EntryBatch::new(who).create(entries))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_redemption_lowers_only_the_reserve_of_its_risk_and_never_below_zero(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let book = insert_book(&pool, ana.workspace_id(), "Pessoal", BookKind::Personal).await;
    let catalog = catalog(ana.workspace_id(), book.id());
    insert_catalog(&pool, &catalog).await.unwrap();
    let criterion_95 = [
        (date!(2025 - 11 - 10), 0, 500_000, EntryStatus::Settled),
        (date!(2025 - 11 - 12), 1, 200_000, EntryStatus::Settled),
        (date!(2025 - 11 - 13), 2, 100_000, EntryStatus::Settled),
        (date!(2025 - 12 - 05), 3, 50_000, EntryStatus::Settled),
        (date!(2025 - 12 - 05), 0, 5_000, EntryStatus::Settled),
        (date!(2025 - 12 - 10), 4, 120_000, EntryStatus::Settled),
        (date!(2025 - 12 - 20), 3, 30_000, EntryStatus::Pending),
    ];
    save(&pool, &ana, &catalog, &criterion_95).await;
    let without_expenses = reserve(&pool, &ana, &book, TODAY).await;
    assert_eq!(without_expenses.saved, 150_000);
    assert_eq!(without_expenses.target, Err(MissingTarget::NoCompleteMonth));

    let more = [
        (date!(2025 - 12 - 28), 5, 100_000, EntryStatus::Pending),
        (date!(2026 - 01 - 15), 3, 150_001, EntryStatus::Settled),
    ];
    save(&pool, &ana, &catalog, &more).await;
    let before = reserve(&pool, &ana, &book, date!(2026 - 01 - 14)).await;
    let target = before.target.unwrap();
    assert_eq!((before.saved, target.complete_months), (150_000, 1));
    assert_eq!((target.amount, target.missing), (600_000, 450_000));
    assert_eq!(target.covered_months.to_string(), "1.5");
    let after = reserve(&pool, &ana, &book, TODAY).await;
    assert_eq!(after.saved, 0);
    assert_eq!(after.target.unwrap().missing, 600_000);
}

#[sqlx::test(migrations = false)]
async fn the_goal_is_typed_changed_and_only_by_who_can_open_the_book(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let workspace_id = ana.workspace_id();
    let book = insert_book(&pool, workspace_id, "Pessoal", BookKind::Personal).await;
    let bia = actor(workspace_id, &["finance:access"]);
    let person = member(bia.user_id());
    let members = Arc::new(InMemoryFinanceMembers::default());
    members.set(workspace_id, vec![person.clone()]);
    let app = crate::router(FinanceContext::new(pool.clone(), members));
    let shown = |months: i32, version: Option<i32>| json!({ "data": { "months": months, "version": version, "saved": 0, "target": null, "missing_target": "no_complete_month" } });
    let read = send(&app, &ana, "GET", &book, None).await;
    assert_eq!(read, (200, shown(6, None)));

    let goal = |months: i32, version: Option<i32>| json!({ "months": months, "version": version });
    let stranger = owner(Uuid::now_v7());
    let without_finance = actor(workspace_id, &["finance:manage"]);
    for (who, status) in [(&without_finance, 403), (&stranger, 404), (&bia, 404)] {
        for (method, body) in [("GET", None), ("PUT", Some(goal(3, None)))] {
            assert_eq!(send(&app, who, method, &book, body).await.0, status);
        }
    }
    grant(&pool, &book, person.id).await;
    let saved = send(&app, &bia, "PUT", &book, Some(goal(12, None))).await;
    assert_eq!(saved, (200, shown(12, Some(1))));
    for (body, status, field) in [
        (goal(3, None), 409, Value::Null),
        (goal(3, Some(2)), 409, Value::Null),
        (goal(0, Some(1)), 422, json!("months")),
        (goal(61, Some(1)), 422, json!("months")),
        (json!({ "months": 1.5, "version": 1 }), 422, json!("months")),
    ] {
        let (answered, refused) = send(&app, &ana, "PUT", &book, Some(body)).await;
        assert_eq!((answered, &refused["error"]["field"]), (status, &field));
    }
    let saved = send(&app, &ana, "PUT", &book, Some(goal(3, Some(1)))).await;
    assert_eq!(saved, (200, shown(3, Some(2))));
}
