use super::agency_property_people::Team;
use super::commissions::business_book;
use super::deal_properties::{buyer, close, read};
use super::properties::configured;
use super::property_owners::{contact, property, takes_the_role};
use super::property_rentals::{ready, registered};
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

fn credit_card(id: &str, measure: &str, book: &Value, card: &Value) -> Value {
    json!({ "id": id, "source": "credit_card", "measures": [measure],
        "filter": { "book_id": book, "card_id": card } })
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
    let current = usize::from(u8::from(today.month()));
    for (place, (value, shown)) in values.iter().zip(&shown).enumerate() {
        // The book starts in the month before this one. In the others the screen shows zero.
        if place + 2 < current || place + 1 > current {
            assert_eq!((value, shown), (&json!([null, null]), &json!([0, 0])));
        } else {
            assert_eq!(value, shown);
        }
    }
    assert_eq!(values.len(), shown.len());
    assert_eq!(months[0]["label"], format!("Janeiro de {}", today.year()));
    assert_eq!(read_now[4]["columns"][0]["previous_total"], Value::Null);
    assert_eq!(read_now[5]["group_label"], "Categoria");
    assert_eq!(read_now[5]["rows"][0]["values"], json!([25_000]));
    app.close().await;
}

async fn new_card(router: &Router, session: &str, book: &str, name: &str) -> Value {
    let card = json!({ "name": name, "limit": 100_000, "closing_day": 10, "due_day": 20, "last_digits": "4321" });
    let uri = format!("/api/finance/books/{book}/cards");
    let (status, card) = call(router, session, "POST", &uri, card).await;
    assert_eq!(status, 201, "{card}");
    card["data"]["id"].clone()
}

async fn buy(
    router: &Router,
    session: &str,
    book: &str,
    card: &Value,
    day: time::Date,
    amount: i64,
) {
    let base = format!("/api/finance/books/{book}");
    let catalog = read(router, session, &format!("{base}/catalog")).await;
    let mut categories = catalog["data"]["categories"].as_array().unwrap().iter();
    let category = categories.find(|category| category["group"] == "expense");
    let entry = json!({
        "action_id": Uuid::now_v7(), "date": day.to_string(), "description": "Compra inventada",
        "category": category.unwrap()["id"], "payment_method": "credit_card", "card": card,
        "amount": amount, "status": "pending", "frequency": "once",
    });
    let (status, answer) = call(router, session, "POST", &format!("{base}/entries"), entry).await;
    assert_eq!(status, 201, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_shows_what_its_screen_does(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let (book, _) = business_book(&router, &session).await;
    let id = book.as_str().unwrap();
    let today = clock::business_date(clock::now());
    let long_ago = today - time::Duration::days(100);
    let accounts = format!("/api/finance/books/{id}/accounts");
    let account = json!({ "name": "Conta inventada" });
    let (status, account) = call(&router, &session, "POST", &accounts, account).await;
    assert_eq!(status, 201, "{account}");
    let account = &account["data"]["id"];

    // One late invoice and the open one, which together exceed the limit.
    let blue = new_card(&router, &session, id, "Azul").await;
    buy(&router, &session, id, &blue, long_ago, 30_000).await;
    buy(&router, &session, id, &blue, today, 90_000).await;
    let green = new_card(&router, &session, id, "Verde").await;
    buy(&router, &session, id, &green, today, 7_000).await;
    let uri = format!("/api/finance/books/{id}/cards");
    let shown = async || {
        let cards = json!([
            credit_card("invoice", "to_pay", &book, &blue),
            credit_card("limit", "available", &book, &blue),
            credit_card("other", "to_pay", &book, &green),
        ]);
        let read_now = numbers(&router, &session, cards).await;
        let screen = read(&router, &session, &uri).await["data"].clone();
        for (card, place) in read_now.iter().zip([0_usize, 0, 1]) {
            // The same names of the screen, and nothing else: never the last digits.
            let mut expected = screen[place].clone();
            for key in ["id", "closing_day", "due_day", "used"] {
                expected.as_object_mut().unwrap().remove(key).unwrap();
            }
            assert_eq!(card["credit_card"], expected);
            assert_eq!((&card["from"], &card["rows"]), (&Value::Null, &Value::Null));
            assert_eq!(card["columns"][0]["previous_total"], Value::Null);
        }
        assert_eq!(read_now[1]["columns"][0]["label"], "Disponível");
        read_now
    };

    let late = shown().await;
    let invoice = |card: &Value| card["credit_card"]["invoice"].clone();
    assert_eq!(total(&late[0]), 30_000);
    assert_eq!(late[0]["columns"][0]["label"], "Fatura");
    assert_eq!(late[0]["unit"], "cents");
    assert_eq!(invoice(&late[0])["status"], "late");
    assert_eq!(total(&late[1]), -20_000);
    assert_eq!(total(&late[2]), 7_000);

    // Paid, it gives its place to the open one.
    let closing = invoice(&late[0])["closing_on"].clone();
    let pay = format!(
        "{uri}/{}/invoices/{}/payments",
        blue.as_str().unwrap(),
        closing.as_str().unwrap()
    );
    let payment = json!({ "action_id": Uuid::now_v7(), "total": 30_000, "account": account,
        "date": today.to_string() });
    let (status, answer) = call(&router, &session, "POST", &pay, payment).await;
    assert!((200..300).contains(&status), "{answer}");
    let open = shown().await;
    assert_eq!(invoice(&open[0])["status"], "open");
    assert_eq!(total(&open[0]), 90_000);
    assert_eq!(total(&open[1]), 10_000);

    // What enters after the payment is what is left to pay, and never the whole invoice.
    buy(&router, &session, id, &blue, long_ago, 5_000).await;
    let part = shown().await;
    assert_eq!(invoice(&part[0])["total"], 35_000);
    assert_eq!(total(&part[0]), 5_000);

    // By hand, because an open invoice is not paid on the screen: all settled, there is nothing to pay.
    let paid = "WITH payment AS (INSERT INTO finance.invoice_payments \
         (id, workspace_id, book_id, card_id, closing_on, paid_on, account_id) \
         SELECT gen_random_uuid(), workspace_id, book_id, card_id, $2::date, $3, $4 \
         FROM finance.entries WHERE card_id = $1 RETURNING id) \
         UPDATE finance.entries SET status = 'settled', invoice_payment_id = payment.id \
         FROM payment WHERE card_id = $1";
    let id_of = |value: &Value| value.as_str().unwrap().parse::<Uuid>().unwrap();
    let closing = invoice(&part[2])["closing_on"].clone();
    let done = sqlx::query(paid)
        .bind(id_of(&green))
        .bind(closing.as_str().unwrap())
        .bind(today)
        .bind(id_of(account))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(done.rows_affected(), 1);
    let settled = shown().await;
    assert_eq!(invoice(&settled[2])["total"], 7_000);
    assert_eq!(total(&settled[2]), 0);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_that_is_removed_foreign_or_invented_is_no_access(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = Person::bia(&pool, "owner").await.sign_in(&router).await;
    let (book, _) = business_book(&router, &of_ana).await;
    let (of_other, _) = business_book(&router, &of_bia).await;
    let id = book.as_str().unwrap();
    let card = new_card(&router, &of_ana, id, "Azul").await;
    let removed = new_card(&router, &of_ana, id, "Verde").await;
    let foreign = new_card(&router, &of_bia, of_other.as_str().unwrap(), "Azul").await;
    let uri = format!(
        "/api/finance/books/{id}/cards/{}",
        removed.as_str().unwrap()
    );
    let (status, answer) = call(&router, &of_ana, "DELETE", &uri, json!({})).await;
    assert!((200..300).contains(&status), "{answer}");

    let invented = json!(Uuid::now_v7());
    let of = |book: &Value, card: &Value| credit_card("a", "to_pay", book, card);
    let reading = async |session: &str, asked: Value| {
        let read = numbers(&router, session, json!([asked])).await;
        read[0].clone()
    };
    assert_eq!(reading(&of_ana, of(&book, &card)).await["state"], "ok");
    let closed = reading(&of_ana, of(&invented, &card)).await;
    assert_eq!(
        (&closed["state"], &closed["credit_card"]),
        (&json!("no_access"), &Value::Null)
    );
    for card in [&invented, &removed, &foreign] {
        assert_eq!(reading(&of_ana, of(&book, card)).await, closed);
        // Stored like any other: the saving never tells them apart.
        let mut kept = of(&book, card);
        for (key, value) in [
            ("kind", json!("numbers")),
            ("chart", json!("number")),
            ("width", json!(3)),
            ("height", json!(3)),
        ] {
            kept[key] = value;
        }
        let body = json!({ "name": "Cartões", "cards": [kept] });
        let (status, answer) = call(&router, &of_ana, "POST", "/api/dashboards", body).await;
        assert_eq!(
            (status, &answer["data"]["cards"][0]),
            (201, &kept),
            "{answer}"
        );
    }
    assert_eq!(reading(&of_bia, of(&book, &card)).await, closed);
    assert_eq!(reading(&of_ana, of(&of_other, &foreign)).await, closed);

    // Checked at each reading: the same session loses the card with the role.
    sqlx::query("UPDATE auth.members SET role = 'broker' WHERE user_id = $1")
        .bind(ana.user_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(reading(&of_ana, of(&book, &card)).await, closed);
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
    assert_eq!(without_months.await, ["ok", "no_access"]);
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

fn total(card: &Value) -> &Value {
    assert_eq!(card["state"], "ok", "{card}");
    &card["columns"][0]["total"]
}

async fn listed(router: &Router, session: &str, uri: &str) -> Value {
    read(router, session, uri).await["meta"]["total"].clone()
}

#[sqlx::test(migrations = false)]
async fn the_cards_of_deals_and_customers_show_the_numbers_of_their_screens(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let customer = contact(&router, &session, buyer()).await;
    let of_an_ad = json!({ "name": "Lia Inventada", "whatsapp": "62900000007", "source": "ad" });
    contact(&router, &session, of_an_ad).await;
    let deal = async |value: Option<i64>| {
        let card = json!({ "contact_id": customer, "property_title": "Casa Inventada", "value_cents": value });
        let (status, created) = call(&router, &session, "POST", "/api/deals", card).await;
        assert_eq!(status, 201, "{created}");
        format!("/api/deals/{}", created["data"]["id"].as_str().unwrap())
    };
    let value = |id: &str, source: &str| with(counted(id, source), "measures", json!(["value"]));
    let this_month = |card| with(card, "period", json!("this_month"));

    let lost = deal(Some(20_000_000)).await;
    let nothing_yet = deal(None).await;
    let lose = json!({ "version": 1, "reason": "gave_up" });
    let losing = format!("{lost}/lose");
    let (status, answer) = call(&router, &session, "POST", &losing, lose).await;
    assert_eq!(status, 200, "{answer}");
    // One open deal, and without a value: that is not zero.
    let by_stage = with(value("c", "open_deals"), "group_by", json!("stage"));
    let cards = json!([
        value("a", "open_deals"),
        counted("b", "open_deals"),
        by_stage
    ]);
    let read_now = numbers(&router, &session, cards).await;
    assert_eq!(total(&read_now[0]), &Value::Null);
    assert_eq!(total(&read_now[1]), 1);
    let stages = &read_now[2]["rows"];
    assert_eq!(stages[0]["values"], json!([null]));
    assert_eq!(stages[1]["values"], json!([0]), "a stage without deals");

    let (method, uri, mut body) = close(&nothing_yet, 1);
    body["closed_on"] = json!(clock::business_date(clock::now()).to_string());
    let (status, answer) = call(&router, &session, method, &uri, body).await;
    assert_eq!(status, 200, "{answer}");
    deal(Some(50_000_000)).await;
    deal(Some(1_000_000)).await;
    let board = read(&router, &session, "/api/deals/board").await["data"].clone();
    let stage = board[0]["stage"]["id"].clone();
    let in_stage = |stage: &Value| {
        let card = value("stage", "open_deals");
        with(card, "filter", json!({ "stage_id": stage }))
    };
    let grouped = |card, group: &str| with(card, "group_by", json!(group));
    let cards = json!([
        grouped(value("stages", "open_deals"), "stage"),
        in_stage(&stage),
        this_month(value("closed", "closed_deals")),
        grouped(this_month(counted("reasons", "lost_deals")), "reason"),
        with(in_stage(&json!(Uuid::now_v7())), "id", json!("invented")),
        grouped(counted("origins", "customers"), "origin"),
        this_month(counted("new", "customers")),
        grouped(
            with(counted("months", "customers"), "period", json!("this_year")),
            "month"
        ),
    ]);
    let read_now = numbers(&router, &session, cards).await;
    let [stages, one, closed, reasons, invented, origins, new, months] = &read_now[..] else {
        panic!("{read_now:?}");
    };
    assert_eq!(total(stages), 51_000_000);
    assert_eq!(stages["rows"][0]["key"], stage);
    assert_eq!(stages["rows"][0]["label"], board[0]["stage"]["name"]);
    assert_eq!(total(one), 51_000_000);
    assert_eq!(board[0]["total"], 2);
    assert_eq!(total(closed), 34_000_000);
    assert_eq!(closed["columns"][0]["previous_total"], 0);
    assert_eq!(closed["undated"], Value::Null);
    assert_eq!(total(reasons), 1);
    assert_eq!(reasons["rows"][0]["label"], "Desistiu");
    assert_eq!(reasons["undated"], 0);
    assert_eq!(invented["state"], "no_access");
    assert_eq!(
        total(origins),
        &listed(&router, &session, "/api/contacts").await
    );
    let labels: Vec<&Value> = origins["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["label"])
        .collect();
    assert_eq!(labels, ["Anúncio", "Não informada"]);
    assert_eq!(total(new), 2);
    let today = clock::business_date(clock::now());
    let current = usize::from(u8::from(today.month())) - 1;
    for (place, row) in months["rows"].as_array().unwrap().iter().enumerate() {
        // The first customer is of today.
        let expected = if place == current {
            json!([2])
        } else {
            json!([null])
        };
        assert_eq!(row["values"], expected, "{}", row["key"]);
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_cards_of_properties_and_rentals_show_the_numbers_of_their_screens(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for category in ["house", "apartment"] {
        property(&router, &session, json!({ "category": category })).await;
    }
    let ready = ready(&router, &session).await;
    let management = json!({ "management": { "rent_receiver": "broker", "fee_cents": 25_000,
        "fee_percentage": null, "fee_base": null, "transfer_day": 5 } });
    let (rental, _) = registered(&router, &session, &ready, management).await;
    let control =
        json!({ "rental_version": 1, "first_month": "2026-01", "charged_month": "current" });
    let uri = format!("{rental}/month-control");
    let (status, answer) = call(&router, &session, "PUT", &uri, control).await;
    assert_eq!(status, 200, "{answer}");

    let statuses = with(
        counted("statuses", "properties"),
        "group_by",
        json!("status"),
    );
    let read_now = numbers(&router, &session, json!([statuses])).await;
    assert_eq!(total(&read_now[0]), 3);
    let row = json!({ "key": "rented", "label": "Alugado", "values": [1] });
    assert_eq!(read_now[0]["rows"][3], row);
    let of = |id: &str, measure: &str| with(rent(id), "measures", json!([measure]));
    let cards = json!([
        counted("all", "properties"),
        with(
            counted("types", "properties"),
            "group_by",
            json!("property_category")
        ),
        of("receive", "to_receive"),
        of("late", "late"),
        of("transfer", "to_transfer"),
        of("fee", "fee"),
    ]);
    let read_now = numbers(&router, &session, cards).await;
    // As the list opens: not the rented one.
    let list = listed(&router, &session, "/api/properties").await;
    assert_eq!((total(&read_now[0]), &list), (&json!(2), &json!(2)));
    assert_eq!(read_now[0]["counted"], "account");
    let mut types: Vec<&Value> = read_now[1]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["label"])
        .collect();
    types.sort_by_key(|label| label.to_string());
    assert_eq!(types, ["Apartamento", "Casa"]);

    let summary = read(&router, &session, "/api/properties/rental-months/summary").await;
    let summary = &summary["data"];
    assert_ne!(summary["late_cents"], 0);
    for (card, field) in read_now[2..].iter().zip([
        "to_receive_cents",
        "late_cents",
        "to_transfer_cents",
        "fee_to_receive_cents",
    ]) {
        assert_eq!(total(card), &summary[field], "{field}");
        // Only what is to be received is of the month.
        let has_dates = !card["from"].is_null();
        assert_eq!(has_dates, field == "to_receive_cents", "{field}");
        assert_eq!(card["columns"][0]["previous_total"], Value::Null);
        assert_eq!(card["counted"], Value::Null);
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_role_of_an_individual_account_reads_only_what_its_screens_open(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let of_ana = owner.sign_in(&router).await;
    contact(&router, &of_ana, buyer()).await;
    property(&router, &of_ana, json!({})).await;
    takes_the_role(&pool, &bia, &owner, "broker").await;
    let of_bia = bia.sign_in(&router).await;
    let (ok, no) = ("ok", "no_access");
    for (role, expected) in [
        ("admin", [ok; 4]),
        ("broker", [ok; 4]),
        ("assistant", [ok, ok, ok, no]),
        ("finance", [no; 4]),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        let cards = json!([
            counted("a", "customers"),
            counted("b", "open_deals"),
            counted("c", "properties"),
            rent("d"),
        ]);
        let read_now = numbers(&router, &of_bia, cards).await;
        let states: Vec<&Value> = read_now.iter().map(|card| &card["state"]).collect();
        assert_eq!(states, expected, "{role}");
        for card in read_now.iter().filter(|card| card["state"] == no) {
            assert_eq!(
                (&card["columns"], &card["counted"]),
                (&json!([]), &Value::Null)
            );
        }
    }
    app.close().await;
}

/// In an agency, with the properties open to it.
#[sqlx::test(migrations = false)]
async fn a_broker_never_counts_what_is_of_a_colleague(pool: PgPool) {
    let team = Team::new(&pool).await;
    team.customer(&team.of_bia, "Rui da Bia").await;
    for name in ["Lia do Caio", "Sol do Caio"] {
        let customer = team.customer(&team.of_caio, name).await;
        let deal = json!({ "contact_id": customer, "property_title": "Casa Inventada", "value_cents": 100 });
        let deal = team.call(&team.of_caio, "POST", "/api/deals", deal).await;
        assert_eq!(deal.0, 201, "{}", deal.1);
    }
    team.property("agency", team.bia_id, &[]).await;
    team.property("agency", team.caio_id, &[]).await;
    team.property("captor", team.caio_id, &[]).await;
    let cards = json!([
        counted("customers", "customers"),
        counted("deals", "open_deals"),
        with(counted("value", "open_deals"), "measures", json!(["value"])),
        counted("properties", "properties"),
        rent("rentals"),
    ]);
    for (session, expected, which) in [
        (&team.of_bia, [1, 0, 0, 1], "captured"),
        (&team.of_caio, [2, 2, 200, 2], "captured"),
        (&team.of_ana, [3, 2, 200, 3], "agency"),
    ] {
        let read_now = numbers(&team.router, session, cards.clone()).await;
        let totals: Vec<&Value> = read_now[..4].iter().map(total).collect();
        assert_eq!(totals, expected, "{which}");
        assert_eq!(read_now[3]["counted"], which);
        assert_eq!(
            read_now[4]["state"], "no_access",
            "the months are closed to agencies"
        );
        let contacts = listed(&team.router, session, "/api/contacts").await;
        assert_eq!(totals[0], &contacts);
    }
}

#[sqlx::test(migrations = false)]
async fn who_loses_a_book_that_was_shared_reads_no_more_of_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let of_ana = owner.sign_in(&router).await;
    let (book, _) = business_book(&router, &of_ana).await;
    takes_the_role(&pool, &bia, &owner, "broker").await;
    let member: Uuid = sqlx::query_scalar(
        "UPDATE auth.members SET finance_granted = true WHERE user_id = $1 RETURNING id",
    )
    .bind(bia.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let of_bia = bia.sign_in(&router).await;
    let uri = format!("/api/finance/books/{}", book.as_str().unwrap());
    let state = async || {
        let cards = json!([finance("a", &book, json!(["income"]))]);
        numbers(&router, &of_bia, cards).await[0]["state"].clone()
    };
    assert_eq!(state().await, "no_access");
    for (members, expected) in [(vec![member], "ok"), (vec![], "no_access")] {
        let books = read(&router, &of_ana, "/api/finance/books").await["data"].clone();
        let mut books = books.as_array().unwrap().iter();
        let version = &books.find(|one| one["id"] == book).unwrap()["version"];
        let body = json!({ "version": version, "name": "Empresa", "member_ids": members });
        let (status, answer) = call(&router, &of_ana, "PUT", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
        assert_eq!(state().await, expected);
    }
    app.close().await;
}
