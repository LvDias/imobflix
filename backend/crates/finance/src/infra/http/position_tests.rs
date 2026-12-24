use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, clock};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::NetWorthRepository;
use crate::context::FinanceContext;
use crate::enterprise::value_objects::{BookKind, EntryGroup, Month};
use crate::infra::database::PostgresNetWorthRepository;
use crate::test_support::fictional_year::{FictionalYear, TODAY, expected_table, reais};
use crate::test_support::{Catalog, actor, grant, insert_book, member, migrated, owner};

struct Api {
    router: Router,
    members: Arc<InMemoryFinanceMembers>,
}

impl Api {
    fn new(pool: &PgPool) -> Self {
        let members = Arc::new(InMemoryFinanceMembers::default());
        let context = FinanceContext::new(pool.clone(), members.clone());
        Self {
            router: crate::router(context),
            members,
        }
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: &Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/finance/books/{uri}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = self.router.clone().layer(Extension(who.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn get(&self, who: &Actor, uri: &str) -> Value {
        let (status, body) = self.send(who, "GET", uri, &Value::Null).await;
        assert_eq!(status, 200, "{uri} {body}");
        body
    }

    async fn post(&self, who: &Actor, uri: &str, mut body: Value) -> Value {
        body["action_id"] = json!(Uuid::now_v7());
        let (status, answer) = self.send(who, "POST", uri, &body).await;
        assert_eq!(status, 201, "{uri} {answer}");
        answer["data"].clone()
    }
}

fn percent(cell: &str) -> String {
    cell.trim_end_matches('%').replace(',', ".")
}

fn bodies() -> [(&'static str, Value); 3] {
    [
        (
            "card-debts",
            json!({
                "name": "Cartão antigo", "balance": 320_000, "monthly_rate": "12.50",
                "monthly_payment": 60_000, "card": null
            }),
        ),
        (
            "loans",
            json!({
                "name": "Carro", "installment": 125_000, "total_installments": 48,
                "paid_installments": 30, "next_due_on": "2026-01-31", "monthly_rate": "1.5"
            }),
        ),
        (
            "assets",
            json!({
                "name": "Sala", "kind": "property", "value": 42_000_000,
                "valued_on": "2026-01-10", "note": null
            }),
        ),
    ]
}

fn month_after(months: i64) -> (i64, i64) {
    let today = Month::of(clock::business_date(clock::now()));
    let end = today.plus(i32::try_from(months).unwrap());
    (end.year().into(), end.number().into())
}

#[sqlx::test(migrations = false)]
async fn loans_debts_and_net_worth_match_the_fictional_year(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let api = Api::new(&pool);
    let ana = &year.owner;
    let personal = year.personal.book.id();
    let business = year.business.book.id();

    let loans = expected_table("Rule 10: loans, PF", 0);
    let mut owed = 0;
    for row in &loans {
        let remaining: u16 = row[2].parse().unwrap();
        let rate = Some(percent(row[3])).filter(|rate| rate != "none");
        let body = json!({
            "name": row[0], "installment": reais(row[1]), "total_installments": remaining + 5,
            "paid_installments": 5, "next_due_on": "2026-02-10", "monthly_rate": rate
        });
        let loan = api.post(ana, &format!("{personal}/loans"), body).await;
        assert_eq!(loan["outstanding"], reais(row[4]), "{}", row[0]);
        owed += reais(row[4]);
    }
    let listed = api.get(ana, &format!("{personal}/loans")).await;
    assert_eq!(listed["total"], owed);

    let section = "Rule 11: card debts, PF";
    let mut names = std::collections::HashMap::new();
    for row in expected_table(section, 0) {
        let body = json!({
            "name": row[0], "balance": reais(row[1]), "monthly_rate": percent(row[2]),
            "monthly_payment": reais(row[3]), "card": year.personal.card()
        });
        let debt = api.post(ana, &format!("{personal}/card-debts"), body).await;
        assert_eq!(debt["card"]["name"], "Cartão PF");
        names.insert(debt["id"].as_str().unwrap().to_string(), row[0]);
    }
    let listed = api.get(ana, &format!("{personal}/card-debts")).await;
    let order: Vec<&str> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|debt| debt["name"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["C", "A", "B"]);
    for row in expected_table(section, 1) {
        let uri = format!("{personal}/payoff-simulation?extra={}", reais(row[0]));
        let simulation = api.get(ana, &uri).await["data"].clone();
        let plan = &simulation["with_extra"];
        let months: i64 = row[1].strip_suffix(" months").unwrap().parse().unwrap();
        assert_eq!(plan["total"]["months"], months);
        assert_eq!(plan["total"]["interest"], reais(row[6]));
        let ends = &plan["total"];
        assert_eq!(
            (
                ends["year"].as_i64().unwrap(),
                ends["month"].as_i64().unwrap()
            ),
            month_after(months)
        );
        let settled: Vec<String> = plan["debts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|debt| {
                let name = names[debt["id"].as_str().unwrap()];
                format!("{name} {}", debt["payoff"]["months"])
            })
            .collect();
        assert_eq!(settled.join(", "), row[2]);
        let interest: Vec<i64> = plan["debts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|debt| debt["payoff"]["interest"].as_i64().unwrap())
            .collect();
        assert_eq!(interest, [reais(row[3]), reais(row[4]), reais(row[5])]);
        let (saved, months) = row[7].split_once(" and ").unwrap_or((row[7], "0 months"));
        let months: i64 = months.strip_suffix(" months").unwrap().parse().unwrap();
        assert_eq!(
            simulation["saving"],
            json!({ "months": months, "interest": reais(saved) })
        );
        if reais(row[0]) == 0 {
            assert_eq!(&listed["plan"], plan);
        }
    }

    for (book_id, value) in [
        (business, 1_200_000),
        (personal, 42_000_000),
        (personal, 5_850_000),
    ] {
        let mut asset = bodies()[2].1.clone();
        asset["value"] = json!(value);
        api.post(ana, &format!("{book_id}/assets"), asset).await;
    }
    let repository = PostgresNetWorthRepository::new(pool.clone());
    let books = [business, personal];
    for (row, book_id) in expected_table("Rule 12: net worth on 2026-01-15", 0)
        .iter()
        .zip(books)
    {
        let worth = repository.net_worth(ana.workspace_id(), book_id, TODAY);
        let worth = worth.await.unwrap();
        let assets = row[1].split(" (").next().unwrap();
        assert_eq!(
            [
                worth.assets,
                worth.investments,
                worth.loans,
                worth.card_debts,
                worth.total()
            ],
            [assets, row[2], row[3], row[4], row[5]].map(reais)
        );
    }
}

#[sqlx::test(migrations = false)]
async fn an_installment_is_recorded_shown_as_an_entry_and_undone(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let catalog = Catalog::stored(&pool, ana.workspace_id()).await;
    let book = catalog.book.book_id;
    let api = Api::new(&pool);
    let loan = api
        .post(&ana, &format!("{book}/loans"), bodies()[1].1.clone())
        .await;
    let uri = format!("{book}/loans/{}", loan["id"].as_str().unwrap());
    let payment = |number: u16, group| {
        json!({
            "number": number, "amount": 130_000, "date": "2026-01-15",
            "category": catalog.category(group)
        })
    };
    let payments = format!("{uri}/payments");
    let wrong = payment(31, EntryGroup::Income);
    let (status, refused) = api.send(&ana, "POST", &payments, &wrong).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("category"))
    );
    let body = payment(31, EntryGroup::Expense);
    let (status, paid) = api.send(&ana, "POST", &payments, &body).await;
    assert_eq!(status, 201, "{paid}");
    assert_eq!(paid["data"]["remaining_installments"], 17);
    assert_eq!(paid["data"]["next_due_on"], "2026-02-28");
    let (status, repeated) = api.send(&ana, "POST", &payments, &body).await;
    assert_eq!(
        (status, &repeated["error"]["code"]),
        (409, &json!("refused"))
    );

    let recorded = api.get(&ana, &payments).await["data"].clone();
    assert_eq!(recorded.as_array().unwrap().len(), 1);
    assert_eq!(recorded[0]["number"], 31);
    let entry_uri = format!(
        "{book}/entries/{}",
        recorded[0]["entry_id"].as_str().unwrap()
    );
    let entry = api.get(&ana, &entry_uri).await["data"].clone();
    assert_eq!(entry["description"], "Carro (31/48)");
    assert_eq!(
        (&entry["origin"], &entry["origin_id"]),
        (&json!("loan"), &loan["id"])
    );
    assert_eq!(entry["is_linked"], true);
    let removal = format!("{entry_uri}?version=1&scope=one");
    let (status, _) = api.send(&ana, "DELETE", &removal, &Value::Null).await;
    assert_eq!(status, 409);
    let removal = format!("{uri}?version=2");
    let (status, _) = api.send(&ana, "DELETE", &removal, &Value::Null).await;
    assert_eq!(status, 409);

    let undo = format!("{payments}/{}", recorded[0]["id"].as_str().unwrap());
    let (status, undone) = api.send(&ana, "DELETE", &undo, &Value::Null).await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(undone["data"]["next_due_on"], "2026-01-31");
    assert_eq!(undone["data"]["outstanding"], loan["outstanding"]);
    let (status, _) = api.send(&ana, "GET", &entry_uri, &Value::Null).await;
    assert_eq!(status, 404);
    let removal = format!("{uri}?version=3");
    let (status, _) = api.send(&ana, "DELETE", &removal, &Value::Null).await;
    assert_eq!(status, 200);
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_a_member_without_the_book_finds_nothing(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let workspace_id = ana.workspace_id();
    let catalog = Catalog::stored(&pool, workspace_id).await;
    let book = catalog.book.book_id;
    let personal = insert_book(&pool, workspace_id, "Pessoal", BookKind::Personal).await;
    let foreign = Catalog::stored(&pool, Uuid::now_v7()).await;
    let api = Api::new(&pool);
    let bia = actor(workspace_id, &["finance:access"]);
    let person = member(bia.user_id());
    grant(&pool, &personal, person.id).await;
    api.members.set(workspace_id, vec![person]);
    let stranger = owner(Uuid::now_v7());
    let no_access = actor(workspace_id, &["audit:read"]);

    let mut routes = vec![
        ("GET", "net-worth".to_string(), Value::Null),
        ("GET", "payoff-simulation?extra=1".to_string(), Value::Null),
    ];
    for (path, body) in bodies() {
        let saved = api
            .post(&ana, &format!("{book}/{path}"), body.clone())
            .await;
        let id = saved["id"].as_str().unwrap();
        let mut create = body.clone();
        create["action_id"] = json!(Uuid::now_v7());
        let mut change = body;
        change["version"] = json!(1);
        routes.push(("GET", path.into(), Value::Null));
        routes.push(("POST", path.into(), create));
        routes.push(("PUT", format!("{path}/{id}"), change));
        routes.push(("DELETE", format!("{path}/{id}?version=1"), Value::Null));
        if path == "loans" {
            let payment = json!({
                "number": 31, "amount": 1, "date": "2026-01-15",
                "category": catalog.category(EntryGroup::Expense)
            });
            routes.push(("GET", format!("{path}/{id}/payments"), Value::Null));
            routes.push(("POST", format!("{path}/{id}/payments"), payment));
            let undo = format!("{path}/{id}/payments/{}", Uuid::now_v7());
            routes.push(("DELETE", undo, Value::Null));
        }
    }
    for (method, path, body) in &routes {
        let uri = format!("{book}/{path}");
        for (who, expected) in [(&bia, 404), (&stranger, 404), (&no_access, 403)] {
            let (status, _) = api.send(who, method, &uri, body).await;
            assert_eq!(status, expected, "{method} {path}");
        }
        if path.contains('/') {
            let uri = format!("{}/{path}", personal.id());
            let (status, _) = api.send(&ana, method, &uri, body).await;
            assert_eq!(status, 404, "{method} {path} in another book");
        }
    }

    let mut debt = bodies()[0].1.clone();
    debt["action_id"] = json!(Uuid::now_v7());
    debt["card"] = json!(foreign.card);
    let uri = format!("{book}/card-debts");
    let (status, refused) = api.send(&ana, "POST", &uri, &debt).await;
    assert_eq!((status, &refused["error"]["field"]), (422, &json!("card")));
    for (path, _) in bodies() {
        let listed = api.get(&ana, &format!("{book}/{path}")).await;
        assert_eq!(listed["data"].as_array().unwrap().len(), 1);
        assert_eq!(listed["data"][0]["version"], 1);
    }
}

#[sqlx::test(migrations = false)]
async fn a_loan_registered_in_february_takes_its_day_from_the_form(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let catalog = Catalog::stored(&pool, ana.workspace_id()).await;
    let loans = format!("{}/loans", catalog.book.book_id);
    let api = Api::new(&pool);
    let mut body = bodies()[1].1.clone();
    body["next_due_on"] = json!("2027-02-28");
    let loan = api.post(&ana, &loans, body.clone()).await;
    assert_eq!(loan["due_day"], 28);
    let uri = format!("{loans}/{}", loan["id"].as_str().unwrap());
    body["version"] = json!(1);
    body["due_day"] = json!(31);
    let (status, changed) = api.send(&ana, "PUT", &uri, &body).await;
    assert_eq!(
        (status, &changed["data"]["due_day"]),
        (200, &json!(31)),
        "{changed}"
    );
    let payment = json!({
        "number": 31, "amount": 130_000, "date": "2027-02-28",
        "category": catalog.category(EntryGroup::Expense)
    });
    let payments = format!("{uri}/payments");
    let (status, paid) = api.send(&ana, "POST", &payments, &payment).await;
    assert_eq!(status, 201, "{paid}");
    assert_eq!(paid["data"]["next_due_on"], "2027-03-31");
}

#[sqlx::test(migrations = false)]
async fn a_form_with_a_wrong_or_missing_field_is_refused_on_it(pool: PgPool) {
    migrated(&pool).await;
    let ana = owner(Uuid::now_v7());
    let catalog = Catalog::stored(&pool, ana.workspace_id()).await;
    let book = catalog.book.book_id;
    let api = Api::new(&pool);
    for (path, field, value) in [
        (0, "name", json!(" ")),
        (0, "balance", json!(0)),
        (0, "monthly_payment", json!(-1)),
        (0, "monthly_rate", json!("100.0001")),
        (0, "monthly_rate", json!("12,5")),
        (1, "installment", json!(100_000_000_000_i64)),
        (1, "total_installments", json!(601)),
        (1, "paid_installments", json!(49)),
        (1, "monthly_rate", json!("-1")),
        (1, "next_due_on", json!("2200-01-01")),
        (1, "due_day", json!(30)),
        (1, "due_day", json!(32)),
        (2, "value", json!(0)),
        (2, "valued_on", json!("1899-12-31")),
        (2, "note", json!("a".repeat(2_001))),
        (2, "external_reference", json!("a".repeat(101))),
    ] {
        let (path, mut body) = bodies()[path].clone();
        body["action_id"] = json!(Uuid::now_v7());
        body[field] = value;
        let uri = format!("{book}/{path}");
        let (status, refused) = api.send(&ana, "POST", &uri, &body).await;
        assert_eq!(status, 422, "{path} {field}");
        assert_eq!(refused["error"]["field"], field, "{path}");
    }
    for (path, body) in bodies() {
        let saved = api
            .post(&ana, &format!("{book}/{path}"), body.clone())
            .await;
        let uri = format!("{book}/{path}/{}", saved["id"].as_str().unwrap());
        for field in body.as_object().unwrap().keys() {
            let mut change = body.clone();
            change["version"] = json!(1);
            change.as_object_mut().unwrap().remove(field);
            let (status, _) = api.send(&ana, "PUT", &uri, &change).await;
            assert_eq!(status, 422, "{path} without {field}");
        }
        let (status, _) = api.send(&ana, "DELETE", &uri, &Value::Null).await;
        assert_eq!(status, 422, "{path} without version");
    }
    for extra in ["-1", "100000000000", "abc"] {
        let uri = format!("{book}/payoff-simulation?extra={extra}");
        let (status, _) = api.send(&ana, "GET", &uri, &Value::Null).await;
        assert_eq!(status, 422, "{extra}");
    }
}
