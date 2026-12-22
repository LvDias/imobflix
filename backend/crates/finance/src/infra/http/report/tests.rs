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
use crate::context::FinanceContext;
use crate::enterprise::entities::{Book, BookCatalog, Category, CategoryData, Entry, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus, Risk};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::fictional_year::{FictionalYear, OPENING_BALANCES, expected_table, reais};
use crate::test_support::{
    Catalog, actor, cents, entry_data, grant, insert_book, insert_catalog, member, migrated, owner,
};

const LINES: [&str; 9] = [
    "income",
    "expense",
    "investment",
    "redemption",
    "contribution",
    "withdrawal",
    "result",
    "balance",
    "accumulated",
];
const KINDS: [BookKind; 2] = [BookKind::Business, BookKind::Personal];

async fn send(
    pool: &PgPool,
    who: &Actor,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let context = FinanceContext::new(pool.clone(), Arc::new(InMemoryFinanceMembers::default()));
    send_to(&crate::router(context), who, method, uri, body).await
}

async fn send_to(
    app: &Router,
    who: &Actor,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let response = app
        .clone()
        .layer(Extension(who.clone()))
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn read(pool: &PgPool, who: &Actor, uri: &str) -> Value {
    let (status, mut body) = send(pool, who, "GET", uri, None).await;
    assert_eq!(status, 200, "{uri} {body}");
    body["data"].take()
}

fn base(book: &Book) -> String {
    format!("/finance/books/{}", book.id())
}

fn line(statement: &Value, part: &str) -> Vec<i64> {
    LINES
        .iter()
        .map(|name| statement[name][part].as_i64().unwrap())
        .collect()
}

fn expected_line(cells: &[&str]) -> Vec<i64> {
    let mut line: Vec<i64> = cells.iter().map(|cell| reais(cell)).collect();
    line.insert(3, 0);
    line
}

async fn load_year(pool: &PgPool) -> FictionalYear {
    let year = FictionalYear::load(pool).await;
    for (kind, amount) in OPENING_BALANCES {
        let uri = format!("{}/opening-balances/2025", base(&year.book(kind).book));
        let body = json!({ "amount": amount, "version": null });
        let (status, saved) = send(pool, &year.owner, "PUT", &uri, Some(body)).await;
        assert_eq!(status, 200);
        let amount = json!({ "counted": amount, "settled": amount });
        let expected = json!({ "year": 2025, "source": "typed", "amount": amount, "version": 1 });
        assert_eq!(saved["data"], expected);
    }
    year
}

#[sqlx::test(migrations = false)]
async fn cash_flow_and_summary_match_every_table_of_the_fictional_year(pool: PgPool) {
    let year = load_year(&pool).await;
    let section = "Rules 1 to 6: every entry that is not cancelled";
    let counted: Vec<Vec<Vec<i64>>> = (0..2)
        .map(|position| {
            let table = expected_table(section, position);
            table.iter().map(|row| expected_line(&row[1..])).collect()
        })
        .collect();
    let mut settled = counted.clone();
    for row in expected_table("The settled part", 0) {
        let month: usize = row[1].parse().unwrap_or(13);
        settled[usize::from(row[0] == "PF")][month - 1] = expected_line(&row[2..]);
    }

    for (index, kind) in KINDS.into_iter().enumerate() {
        let base = base(&year.book(kind).book);
        let flow = read(&pool, &year.owner, &format!("{base}/cash-flow?year=2025")).await;
        let months = flow["months"].as_array().unwrap();
        for (part, expected) in [("counted", &counted[index]), ("settled", &settled[index])] {
            let mut shown: Vec<Vec<i64>> = months
                .iter()
                .map(|month| line(&month["statement"], part))
                .collect();
            shown.push(line(&flow["year"], part));
            assert_eq!(&shown, expected, "{kind:?} {part}");
        }
        for (position, month) in months.iter().enumerate() {
            let number = position + 1;
            assert_eq!(month["month"], number);
            let uri = format!("{base}/summary?year=2025&month={number}");
            let summary = read(&pool, &year.owner, &uri).await;
            assert_eq!(summary["month"]["statement"], month["statement"]);
            assert_eq!(summary["year"]["statement"], flow["year"]);
            assert_eq!(summary["opening_balance"], flow["opening_balance"]);
            assert_eq!(summary["has_entries"], true);
        }

        let next = read(&pool, &year.owner, &format!("{base}/cash-flow?year=2026")).await;
        let december = |table: &Vec<Vec<i64>>| table[11][8];
        let carried = json!({
            "year": 2026,
            "source": "carried",
            "amount": {
                "counted": december(&counted[index]),
                "settled": december(&settled[index]),
            },
            "version": null,
        });
        assert_eq!(next["opening_balance"], carried);
    }
}

#[sqlx::test(migrations = false)]
async fn the_categories_match_the_fictional_year_and_add_up_to_their_group(pool: PgPool) {
    let year = load_year(&pool).await;
    let expected = expected_table("By category, year, not cancelled", 0);
    let groups = [
        ("Receita", "income"),
        ("Gasto", "expense"),
        ("Investimento", "investment"),
        ("Aporte", "contribution"),
        ("Retirada", "withdrawal"),
    ];
    for (kind, name) in KINDS.into_iter().zip(["PJ", "PF"]) {
        let uri = format!("{}/summary?year=2025&month=12", base(&year.book(kind).book));
        let summary = read(&pool, &year.owner, &uri).await;
        for period in ["month", "year"] {
            let categories = summary[period]["categories"].as_array().unwrap();
            for (_, group) in groups {
                for part in ["counted", "settled"] {
                    let sum: i64 = categories
                        .iter()
                        .filter(|category| category["group"] == group)
                        .map(|category| category["totals"][part].as_i64().unwrap())
                        .sum();
                    assert_eq!(summary[period]["statement"][group][part], sum);
                }
            }
        }
        let mut shown: Vec<(String, String, i64)> = summary["year"]["categories"]
            .as_array()
            .unwrap()
            .iter()
            .map(|category| {
                (
                    category["group"].as_str().unwrap().into(),
                    category["name"].as_str().unwrap().into(),
                    category["totals"]["counted"].as_i64().unwrap(),
                )
            })
            .collect();
        shown.sort();
        let mut table: Vec<(String, String, i64)> = expected
            .iter()
            .filter(|row| row[0] == name)
            .map(|row| {
                let group = groups.iter().find(|(label, _)| *label == row[1]).unwrap().1;
                (group.into(), row[2].into(), reais(row[3]))
            })
            .collect();
        table.sort();
        assert_eq!(shown, table);
    }
}

async fn every_number_leads_to_the_entries_that_form_it(pool: &PgPool, who: &Actor, base: &str) {
    let listed = async |filter: &str| -> Value {
        let uri = format!("{base}/entries?per_page=1&{filter}");
        let (status, mut body) = send(pool, who, "GET", &uri, None).await;
        assert_eq!(status, 200, "{uri} {body}");
        body["totals"].take()
    };
    let sum = |totals: &Value, groups: &[(&str, i64)]| -> i64 {
        let signed = groups.iter();
        signed
            .map(|(group, sign)| sign * totals[group].as_i64().unwrap())
            .sum()
    };
    let result = [("income", 1), ("expense", -1)];
    let others = [
        ("investment", -1),
        ("redemption", 1),
        ("contribution", 1),
        ("withdrawal", -1),
    ];
    let every_group = [&result[..], &others[..]].concat();
    for month in 1..=12 {
        let uri = format!("{base}/summary?year=2025&month={month}");
        let summary = read(pool, who, &uri).await;
        let mut periods = vec![("month", format!("year=2025&month={month}"))];
        if month == 12 {
            periods.push(("year", "year=2025".into()));
        }
        for (period, dates) in periods {
            let shown = &summary[period];
            for part in ["counted", "settled"] {
                let filter = format!("{dates}&status={part}");
                let totals = listed(&filter).await;
                for (group, _) in &every_group {
                    let number = &shown["statement"][group][part];
                    assert_eq!(number, &totals[group], "{filter} {group}");
                }
                assert_eq!(
                    shown["statement"]["balance"][part],
                    sum(&totals, &every_group)
                );
                let totals = listed(&format!("{filter}&group=income,expense")).await;
                assert_eq!(shown["statement"]["result"][part], sum(&totals, &result));
                for category in shown["categories"].as_array().unwrap() {
                    let id = category["category_id"].as_str().unwrap();
                    let totals = listed(&format!("{filter}&category={id}")).await;
                    let group = category["group"].as_str().unwrap();
                    assert_eq!(category["totals"][part], totals[group], "{filter} {id}");
                }
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_summary_of_the_fictional_year_matches_the_list_of_entries(pool: PgPool) {
    let year = load_year(&pool).await;
    for kind in KINDS {
        let base = base(&year.book(kind).book);
        every_number_leads_to_the_entries_that_form_it(&pool, &year.owner, &base).await;
    }
}

fn redemption_catalog(workspace_id: Uuid, book_id: Uuid) -> BookCatalog {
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
        ],
        ..Catalog::for_book(workspace_id, book_id).book
    }
}

#[sqlx::test(migrations = false)]
async fn a_redemption_adds_to_the_balance_and_stays_out_of_the_result(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let book = insert_book(&pool, ana.workspace_id(), "Pessoal", BookKind::Personal).await;
    let catalog = redemption_catalog(ana.workspace_id(), book.id());
    insert_catalog(&pool, &catalog).await.unwrap();
    let entries: Vec<Entry> = [
        (date!(2025 - 11 - 10), 0, 500_000, EntryStatus::Settled),
        (date!(2025 - 11 - 12), 1, 200_000, EntryStatus::Settled),
        (date!(2025 - 11 - 13), 2, 100_000, EntryStatus::Settled),
        (date!(2025 - 12 - 05), 3, 50_000, EntryStatus::Settled),
        (date!(2025 - 12 - 05), 0, 5_000, EntryStatus::Settled),
        (date!(2025 - 12 - 10), 4, 120_000, EntryStatus::Settled),
        (date!(2025 - 12 - 20), 3, 30_000, EntryStatus::Pending),
    ]
    .into_iter()
    .map(|(date, category, amount, status): (Date, usize, i64, _)| {
        let data = EntryData {
            date,
            amount: cents(amount),
            status,
            ..entry_data(catalog.categories[category].id())
        };
        Entry::new(&catalog, data).unwrap()
    })
    .collect();
    PostgresEntryRepository::new(pool.clone())
        .save(&EntryBatch::new(&ana).create(entries))
        .await
        .unwrap();
    let uri = format!("{}/opening-balances/2025", base(&book));
    let zero = json!({ "amount": 0, "version": null });
    assert_eq!(send(&pool, &ana, "PUT", &uri, Some(zero)).await.0, 200);

    let flow = read(&pool, &ana, &format!("{}/cash-flow?year=2025", base(&book))).await;
    let november = [500_000, 0, 300_000, 0, 0, 0, 500_000, 200_000, 200_000];
    for (month, part, expected) in [
        (11, "counted", november),
        (11, "settled", november),
        (
            12,
            "counted",
            [5_000, 0, 0, 200_000, 0, 0, 5_000, 205_000, 405_000],
        ),
        (
            12,
            "settled",
            [5_000, 0, 0, 170_000, 0, 0, 5_000, 175_000, 375_000],
        ),
    ] {
        let shown = line(&flow["months"][month - 1]["statement"], part);
        assert_eq!(shown, expected, "{month} {part}");
    }
    every_number_leads_to_the_entries_that_form_it(&pool, &ana, &base(&book)).await;
}

#[sqlx::test(migrations = false)]
async fn an_opening_balance_is_typed_changed_and_given_back_to_the_calculation(pool: PgPool) {
    let year = load_year(&pool).await;
    let base = base(&year.business.book);
    let list = format!("{base}/opening-balances");
    let uri = format!("{list}/2026");
    let listed = read(&pool, &year.owner, &list).await;
    let of = |listed: &Value, year: i32| -> Value {
        let rows = listed.as_array().unwrap();
        rows.iter().find(|row| row["year"] == year).unwrap().clone()
    };
    let calculated = of(&listed, 2026);
    assert_eq!(calculated["source"], "carried");
    assert_eq!(calculated["amount"]["counted"], 1_730_862);
    assert_eq!(of(&listed, 2025)["source"], "typed");

    for (body, status, field) in [
        (json!({ "amount": -5, "version": null }), 200, None),
        (json!({ "amount": 7, "version": null }), 409, None),
        (json!({ "amount": 7, "version": 1 }), 200, None),
        (json!({ "amount": 8, "version": 1 }), 409, None),
        (json!({ "amount": 1.5, "version": 2 }), 422, Some("amount")),
        (json!({ "amount": "1", "version": 2 }), 422, Some("amount")),
        (json!({ "version": 2 }), 422, None),
        (
            json!({ "amount": 100_000_000_000_i64, "version": 2 }),
            422,
            Some("amount"),
        ),
    ] {
        let (answered, saved) = send(&pool, &year.owner, "PUT", &uri, Some(body.clone())).await;
        assert_eq!(answered, status, "{body}");
        if let Some(field) = field {
            assert_eq!(saved["error"]["field"], field, "{body}");
        }
    }
    let flow = read(&pool, &year.owner, &format!("{base}/cash-flow?year=2026")).await;
    assert_eq!(flow["opening_balance"]["version"], 2);
    assert_eq!(
        flow["year"]["accumulated"],
        json!({ "counted": 7, "settled": 7 })
    );

    for (query, status) in [("", 422), ("?version=1", 409)] {
        let refused = send(&pool, &year.owner, "DELETE", &format!("{uri}{query}"), None).await;
        assert_eq!(refused.0, status);
    }
    let current = format!("{uri}?version=2");
    let (status, removed) = send(&pool, &year.owner, "DELETE", &current, None).await;
    assert_eq!((status, &removed["data"]), (200, &calculated));
    let again = send(&pool, &year.owner, "DELETE", &current, None).await;
    assert_eq!(again.0, 404);
    let typed_again = json!({ "amount": 9, "version": null });
    let saved = send(&pool, &year.owner, "PUT", &uri, Some(typed_again)).await;
    assert_eq!(saved.1["data"]["version"], 3);
    let stale = json!({ "amount": 10, "version": 2 });
    let refused = send(&pool, &year.owner, "PUT", &uri, Some(stale)).await;
    assert_eq!(refused.0, 409);
    let refused = send(&pool, &year.owner, "DELETE", &current, None).await;
    assert_eq!(refused.0, 409);

    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'action' FROM kernel.outbox \
         WHERE payload->>'entity' = 'finance.opening_balance' \
         AND payload->'changes'->>'year' IS DISTINCT FROM '2025' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audited, ["created", "updated", "deleted", "created"]);
}

#[sqlx::test(migrations = false)]
async fn invalid_periods_are_refused_on_their_field(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let book = insert_book(&pool, ana.workspace_id(), "Empresa", BookKind::Business).await;
    for (query, field) in [
        ("summary?year=2025&month=13", "month"),
        ("summary?year=2025&month=0", "month"),
        ("summary?year=2025&month=300", "month"),
        ("summary?year=1899&month=1", "year"),
        ("cash-flow?year=2200", "year"),
        ("cash-flow?year=abc", "year"),
    ] {
        let uri = format!("{}/{query}", base(&book));
        let (status, body) = send(&pool, &ana, "GET", &uri, None).await;
        assert_eq!(
            (status, &body["error"]["field"]),
            (422, &json!(field)),
            "{query}"
        );
    }
    let empty = read(
        &pool,
        &ana,
        &format!("{}/summary?year=2025&month=1", base(&book)),
    )
    .await;
    assert_eq!(empty["has_entries"], false);
    assert_eq!(empty["opening_balance"]["source"], "zero");
    assert_eq!(line(&empty["year"]["statement"], "counted"), [0; 9]);
}

#[sqlx::test(migrations = false)]
async fn a_book_answers_only_who_can_open_it(pool: PgPool) {
    let year = load_year(&pool).await;
    let workspace_id = year.owner.workspace_id();
    let bia = actor(workspace_id, &["finance:access"]);
    let person = member(bia.user_id());
    let members = Arc::new(InMemoryFinanceMembers::default());
    members.set(workspace_id, vec![person.clone()]);
    grant(&pool, &year.personal.book, person.id).await;
    let app = crate::router(FinanceContext::new(pool.clone(), members));
    let stranger = owner(Uuid::now_v7());
    let without_finance = actor(workspace_id, &["finance:manage"]);

    let body = json!({ "amount": 1, "version": 1 });
    for (method, path, body) in [
        ("GET", "summary?year=2025&month=1", None),
        ("GET", "cash-flow?year=2025", None),
        ("GET", "opening-balances", None),
        ("PUT", "opening-balances/2025", Some(body)),
        ("DELETE", "opening-balances/2025?version=1", None),
    ] {
        for (who, book, status) in [
            (&without_finance, &year.personal.book, 403),
            (&stranger, &year.personal.book, 404),
            (&bia, &year.business.book, 404),
        ] {
            let uri = format!("{}/{path}", base(book));
            let refused = send_to(&app, who, method, &uri, body.clone()).await;
            assert_eq!(refused.0, status, "{method} {path}");
        }
    }
    let unchanged = read(
        &pool,
        &year.owner,
        &format!("{}/opening-balances", base(&year.personal.book)),
    )
    .await;
    let rows = unchanged.as_array().unwrap();
    let typed = rows.iter().find(|row| row["year"] == 2025).unwrap();
    assert_eq!(
        (&typed["version"], &typed["amount"]["counted"]),
        (&json!(1), &json!(-35_000))
    );

    let uri = format!("{}/opening-balances/2025", base(&year.personal.book));
    let body = json!({ "amount": 1, "version": 1 });
    assert_eq!(send_to(&app, &bia, "PUT", &uri, Some(body)).await.0, 200);
}
