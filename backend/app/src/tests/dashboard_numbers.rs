use super::commissions::business_book;
use super::deal_properties::read;
use super::properties::configured;
use super::*;

const URI: &str = "/api/dashboard-numbers";

fn finance(id: &str, book: &Value, measures: Value) -> Value {
    json!({ "id": id, "source": "finance_results", "measures": measures, "period": "this_month",
        "filter": { "book_id": book } })
}

fn with(mut card: Value, key: &str, value: Value) -> Value {
    card[key] = value;
    card
}

fn counted(id: &str, source: &str) -> Value {
    json!({ "id": id, "source": source, "measures": ["count"] })
}

fn rent(id: &str) -> Value {
    json!({ "id": id, "source": "rental_month", "measures": ["late"], "period": "this_month" })
}

async fn numbers(router: &Router, session: &str, cards: Value) -> Vec<Value> {
    let body = json!({ "cards": cards });
    let (status, answer) = call(router, session, "POST", URI, body).await;
    assert_eq!(status, 200, "{answer}");
    answer["data"].as_array().unwrap().clone()
}

/// Each one is the date, the group of the category, the amount and the status.
async fn entries(router: &Router, session: &str, book: &str, of: &[(&str, &str, i64, &str)]) {
    let uri = format!("/api/finance/books/{book}/catalog");
    let catalog = read(router, session, &uri).await;
    let categories = catalog["data"]["categories"].as_array().unwrap();
    for (date, group, amount, status) in of {
        let category = categories
            .iter()
            .find(|category| category["group"] == *group);
        let entry = json!({
            "action_id": Uuid::now_v7(), "date": date, "description": "Lançamento inventado",
            "category": category.unwrap()["id"], "payment_method": "pix", "amount": amount,
            "status": status, "frequency": "once",
        });
        let uri = format!("/api/finance/books/{book}/entries");
        let (code, answer) = call(router, session, "POST", &uri, entry).await;
        assert_eq!(code, 201, "{answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_cards_of_finance_show_the_numbers_of_its_screens(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let (book, _) = business_book(&router, &session).await;
    let id = book.as_str().unwrap();
    let today = clock::business_date(clock::now());
    let first = today.replace_day(1).unwrap();
    let before = first - time::Duration::DAY;
    let (now, before) = (first.to_string(), before.to_string());
    let of = [
        (now.as_str(), "income", 90_000, "settled"),
        (now.as_str(), "income", 10_000, "pending"),
        (now.as_str(), "expense", 25_000, "settled"),
        (before.as_str(), "income", 40_000, "settled"),
    ];
    entries(&router, &session, id, &of).await;

    let all = json!(["income", "expense"]);
    let pending = json!({ "book_id": book, "with_pending": true });
    let year = |card| {
        with(
            with(card, "period", json!("this_year")),
            "group_by",
            json!("month"),
        )
    };
    let cards = json!([
        finance("income", &book, json!(["income"])),
        with(
            finance("pending", &book, json!(["income"])),
            "filter",
            pending
        ),
        finance("result", &book, json!(["result"])),
        finance("balance", &book, json!(["balance"])),
        year(finance("months", &book, all)),
        with(
            finance("parts", &book, json!(["expense"])),
            "group_by",
            json!("category")
        ),
    ]);
    let read_now = numbers(&router, &session, cards).await;
    let uri = format!(
        "/api/finance/books/{id}/summary?year={}&month={}",
        today.year(),
        u8::from(today.month())
    );
    let screen = read(&router, &session, &uri).await["data"].clone();
    let month = &screen["month"]["statement"];
    let total = |place: usize, column: usize| &read_now[place]["columns"][column]["total"];
    assert_eq!(total(0, 0), &json!(90_000));
    assert_eq!(total(0, 0), &month["income"]["settled"]);
    assert_eq!(total(1, 0), &month["income"]["counted"]);
    assert_eq!(total(2, 0), &month["result"]["settled"]);
    assert_eq!(total(3, 0), &month["balance"]["settled"]);
    let of_year = &screen["year"]["statement"];
    assert_eq!(total(4, 0), &of_year["income"]["settled"]);
    assert_eq!(total(4, 1), &of_year["expense"]["settled"]);

    let income = &read_now[0];
    assert_eq!(income["state"], "ok");
    assert_eq!(income["unit"], "cents");
    assert_eq!(income["from"], json!(first.to_string()));
    assert_eq!(income["columns"][0]["label"], "Receitas");
    assert_eq!(income["columns"][0]["previous_total"], 40_000);
    assert_eq!(
        (&income["rows"], &income["undated"]),
        (&Value::Null, &Value::Null)
    );

    let uri = format!("/api/finance/books/{id}/cash-flow?year={}", today.year());
    let flow = read(&router, &session, &uri).await["data"]["months"].clone();
    let shown: Vec<Value> = flow
        .as_array()
        .unwrap()
        .iter()
        .map(|month| {
            json!([
                month["statement"]["income"]["settled"],
                month["statement"]["expense"]["settled"]
            ])
        })
        .collect();
    let months = read_now[4]["rows"].as_array().unwrap();
    let values: Vec<Value> = months.iter().map(|row| row["values"].clone()).collect();
    assert_eq!(values, shown);
    assert_eq!(months[0]["label"], format!("Janeiro de {}", today.year()));
    assert_eq!(read_now[4]["columns"][0]["previous_total"], Value::Null);
    assert_eq!(read_now[5]["group_label"], "Categoria");
    assert_eq!(read_now[5]["rows"][0]["values"], json!([25_000]));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn what_a_person_does_not_open_is_no_access_whatever_the_reason(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let (book, category) = business_book(&router, &of_ana).await;
    let (_, foreign) = business_book(&router, &of_bia).await;
    let invented = json!(Uuid::now_v7());
    let income = |book: &Value| json!([finance("a", book, json!(["income"]))]);
    let of_category = |category: &Value| {
        let filter = json!({ "book_id": book, "category_id": category });
        json!([with(
            finance("a", &book, json!(["income"])),
            "filter",
            filter
        )])
    };

    let real = numbers(&router, &of_bia, income(&book)).await;
    assert_eq!(real[0]["state"], "no_access");
    assert_eq!(real, numbers(&router, &of_bia, income(&invented)).await);
    // A category without entries is of the book, and its number is zero.
    let empty = numbers(&router, &of_ana, of_category(&category)).await;
    assert_eq!(empty[0]["columns"][0]["total"], 0);
    let other = numbers(&router, &of_ana, of_category(&foreign)).await;
    assert_eq!(other, real);
    assert_eq!(
        other,
        numbers(&router, &of_ana, of_category(&invented)).await
    );

    // Checked at each reading: the same session loses the book with the role.
    for role in ["broker", "assistant", "finance"] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(ana.user_id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            numbers(&router, &of_ana, income(&book)).await,
            real,
            "{role}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn properties_and_rentals_that_are_off_are_no_access(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let session = Person::ana(&pool).await;
    let state = async |config: AuthConfig| {
        let router = configured(&app, config);
        let cards = json!([counted("a", "properties"), rent("b")]);
        let read = numbers(&router, &session.sign_in(&router).await, cards).await;
        [read[0]["state"].clone(), read[1]["state"].clone()]
    };
    let off = state(AuthConfig {
        properties_enabled: false,
        rental_months_enabled: true,
        ..auth_config()
    });
    assert_eq!(off.await, ["no_access", "no_access"]);
    let without_months = state(AuthConfig {
        properties_enabled: true,
        rental_months_enabled: false,
        ..auth_config()
    });
    let [properties, months] = without_months.await;
    assert_ne!(properties, "no_access");
    assert_eq!(months, "no_access");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_slow_database_fails_only_the_card_and_never_the_other_screens(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let (book, _) = business_book(&router, &session).await;
    let mut holding = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE finance.entries IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *holding)
        .await
        .unwrap();
    let cards = json!([
        finance("slow", &book, json!(["income"])),
        finance("other", &json!(Uuid::now_v7()), json!(["income"])),
    ]);
    let started = std::time::Instant::now();
    let states: Vec<Value> = numbers(&router, &session, cards.clone())
        .await
        .into_iter()
        .map(|card| card["state"].clone())
        .collect();
    assert_eq!(states, ["failed", "no_access"]);
    assert!(started.elapsed() < std::time::Duration::from_secs(8));

    let time: String = sqlx::query_scalar("SHOW statement_timeout")
        .fetch_one(&app)
        .await
        .unwrap();
    assert_eq!(time, "0", "the limit is only of the dashboards");
    holding.rollback().await.unwrap();
    let again = numbers(&router, &session, cards).await;
    assert_eq!(again[0]["state"], "ok");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_reading_stores_nothing_and_has_a_limit_for_each_person(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let bia = Person::bia(&pool, "owner").await.sign_in(&router).await;
    for (field, cards) in [
        (
            "cards[0].period",
            json!([with(rent("a"), "period", json!("ontem"))]),
        ),
        (
            "cards[0].measures",
            json!([with(rent("a"), "measures", json!([]))]),
        ),
        ("cards[1].id", json!([rent("a"), rent("a")])),
        (
            "cards[0].title",
            json!([with(rent("a"), "title", json!("x"))]),
        ),
    ] {
        let (status, answer) = call(&router, &ana, "POST", URI, json!({ "cards": cards })).await;
        let refused = (status, &answer["error"]["field"]);
        assert_eq!(refused, (422, &json!(field)), "{answer}");
    }
    for _ in 0..60 {
        numbers(&router, &ana, json!([])).await;
    }
    let (status, answer) = call(&router, &ana, "POST", URI, json!({ "cards": [] })).await;
    assert_eq!(status, 429, "{answer}");
    numbers(&router, &bia, json!([])).await;
    let stored = "SELECT count(*) FROM dashboards.dashboards";
    let stored: i64 = sqlx::query_scalar(stored).fetch_one(&pool).await.unwrap();
    assert_eq!(stored, 0);
    app.close().await;
}
