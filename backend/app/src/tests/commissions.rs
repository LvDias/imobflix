use super::*;

fn repeated(event: &OutboxEvent) -> OutboxEvent {
    OutboxEvent::new(event.workspace_id, &event.event_type, event.payload.clone())
}

async fn publish(pool: &PgPool, events: &[OutboxEvent]) {
    let mut tx = pool.begin().await.unwrap();
    for event in events {
        outbox::publish(&mut tx, event).await.unwrap();
    }
    tx.commit().await.unwrap();
}

fn closing(workspace_id: Uuid, fee_cents: i64) -> [OutboxEvent; 2] {
    let (deal_id, closing_id) = (Uuid::now_v7(), Uuid::now_v7());
    let closed = json!({
        "deal_id": deal_id,
        "closing_id": closing_id,
        "closed_on": "2026-12-22",
        "sale_value_cents": 35_000_000,
        "fee_cents": fee_cents,
        "fee_percentage": "2.6000",
        "parties": [{ "contact_id": Uuid::now_v7(), "role": "buyer" }],
    });
    let reopened = json!({ "deal_id": deal_id, "closing_id": closing_id });
    [
        OutboxEvent::new(workspace_id, DEAL_CLOSED, closed),
        OutboxEvent::new(workspace_id, DEAL_REOPENED, reopened),
    ]
}

pub(super) async fn business_book(router: &Router, session: &str) -> (Value, Value) {
    let book = json!({ "action_id": Uuid::now_v7(), "name": "Empresa", "kind": "business" });
    let (_, book) = call(router, session, "POST", "/api/finance/books", book).await;
    let id = book["data"]["id"].clone();
    let uri = format!("/api/finance/books/{}/catalog", id.as_str().unwrap());
    let (_, catalog) = get_as(router, session, &uri).await;
    let mut categories = catalog["data"]["categories"].as_array().unwrap().iter();
    let income = categories.find(|category| category["group"] == "income");
    (id, income.unwrap()["id"].clone())
}

async fn give_access(pool: &PgPool, workspace_id: Uuid, book: &Value, member_id: Uuid) {
    let book_id: Uuid = book.as_str().unwrap().parse().unwrap();
    sqlx::query(
        "INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES ($1, $2, $3)",
    )
    .bind(workspace_id)
    .bind(book_id)
    .bind(member_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn list(router: &Router, session: &str, view: &str) -> Value {
    let uri = format!("/api/finance/commissions?view={view}");
    let (status, body) = get_as(router, session, &uri).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[sqlx::test(migrations = false)]
async fn events_alone_create_confirm_and_cancel_a_commission_in_any_order(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let (book, category) = business_book(&router, &session).await;
    let [closed, reopened] = closing(ana.workspace_id, 910_000);
    let [early_closed, early_reopened] = closing(ana.workspace_id, 800_000);
    let [free, _] = closing(ana.workspace_id, 0);
    let again = repeated(&closed);
    for events in [
        vec![early_reopened],
        vec![early_closed, closed, again.clone(), free],
    ] {
        publish(&app, &events).await;
        dispatch_all(&app).await;
    }

    let listed = list(&router, &session, "to_review").await;
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["fee"], 910_000);
    assert_eq!(listed["data"][0]["deal"]["property_title"], Value::Null);
    let id = listed["data"][0]["id"].as_str().unwrap();
    let uri = format!("/api/finance/commissions/{id}/confirmation");
    let body = json!({
        "book": book, "category": category, "amount": 910_000,
        "date": "2026-12-30", "installments": 3,
    });
    let (status, confirmed) = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(status, 200, "{confirmed}");
    publish(&app, &[repeated(&again), repeated(&reopened), reopened]).await;
    dispatch_all(&app).await;

    let closed = list(&router, &session, "closed").await;
    assert_eq!(closed["meta"]["total"], 1);
    assert_eq!(closed["data"][0]["status"], "reopened");
    assert_eq!(closed["counts"], json!({ "to_review": 0, "issues": 0 }));
    let entries: Vec<(String, i64)> =
        sqlx::query_as("SELECT status, count(*) FROM finance.entries GROUP BY status")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(entries, [("cancelled".into(), 3)]);
    let failed: i64 =
        sqlx::query_scalar("SELECT count(*) FROM kernel.outbox WHERE processed_at IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(failed, 0);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_deal_names_a_commission_and_the_buyer_only_with_customer_access(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let (book, _) = business_book(&router, &session).await;
    let person = json!({
        "name": "Cliente Inventado",
        "whatsapp": "62900000009",
        "document": { "type": "cpf", "value": "52998224725" },
        "rg": "1234567",
        "zip_code": "74000000",
        "street": "Rua das Flores",
        "number": "10",
        "district": "Centro",
        "city": "Goiânia",
        "state": "GO",
    });
    let (_, contact) = call(&router, &session, "POST", "/api/contacts", person).await;
    let card = json!({ "contact_id": contact["data"]["id"] });
    let (_, deal) = call(&router, &session, "POST", "/api/deals", card).await;
    let deal_id = deal["data"]["id"].as_str().unwrap();
    let close = json!({
        "version": 1,
        "property_title": "Casa Inventada",
        "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 },
        "closed_on": "2026-12-20",
    });
    let uri = format!("/api/deals/{deal_id}/close");
    let (status, answer) = call(&router, &session, "POST", &uri, close).await;
    assert_eq!(status, 200, "{answer}");
    let other = Person::bia(&pool, "owner").await;
    let [mut foreign, _] = closing(other.workspace_id, 500_000);
    foreign.payload["deal_id"] = json!(deal_id);
    publish(&app, &[foreign]).await;
    dispatch_all(&app).await;

    let member_id: Uuid = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(ana.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    give_access(&pool, ana.workspace_id, &book, member_id).await;
    for (role, granted, buyer) in [
        ("owner", false, json!("Cliente Inventado")),
        ("broker", true, json!("Cliente Inventado")),
        ("finance", false, Value::Null),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1, finance_granted = $2 WHERE id = $3")
            .bind(role)
            .bind(granted)
            .bind(member_id)
            .execute(&pool)
            .await
            .unwrap();
        let listed = list(&router, &session, "to_review").await;
        let expected = json!({
            "id": deal_id, "property_title": "Casa Inventada", "buyer_name": buyer,
            "can_open": role != "finance",
        });
        assert_eq!(listed["data"][0]["deal"], expected, "{role}");
        for hidden in ["62900000009", "52998224725", "1234567", "Rua das Flores"] {
            assert!(!listed.to_string().contains(hidden), "{role} {hidden}");
        }
    }
    sqlx::query("UPDATE auth.members SET role = 'owner', finance_granted = false WHERE id = $1")
        .bind(member_id)
        .execute(&pool)
        .await
        .unwrap();
    for (change, opens) in [
        ("transferred_at = now()", false),
        ("transferred_at = NULL", true),
        ("deleted_at = now()", false),
    ] {
        let sql = format!("UPDATE customers.deals SET {change} WHERE id = $1::uuid");
        let changed = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(deal_id);
        assert_eq!(changed.execute(&pool).await.unwrap().rows_affected(), 1);
        let listed = list(&router, &session, "to_review").await;
        assert_eq!(listed["data"][0]["deal"]["can_open"], opens, "{change}");
    }
    let foreign = other.sign_in(&router).await;
    let listed = list(&router, &foreign, "to_review").await;
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["deal"]["property_title"], Value::Null);
    assert_eq!(listed["data"][0]["deal"]["buyer_name"], Value::Null);
    assert_eq!(listed["data"][0]["deal"]["can_open"], false);

    sqlx::query("UPDATE auth.members SET role = 'admin', finance_granted = false WHERE id = $1")
        .bind(member_id)
        .execute(&pool)
        .await
        .unwrap();
    let uri = "/api/finance/commissions?view=to_review";
    let (status, _) = get_as(&router, &session, uri).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    app.close().await;
}

/// Who has the access to Financeiro reads every commission, also of a deal they do not see.
#[sqlx::test(migrations = false)]
async fn the_deal_of_a_colleague_tells_a_broker_as_little_as_one_that_left(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = customer_ownership::agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let (book, _) = business_book(&router, &of_ana).await;
    let member_id = customer_ownership::member_of(&pool, &bia).await;
    sqlx::query("UPDATE auth.members SET finance_granted = true WHERE id = $1")
        .bind(member_id)
        .execute(&pool)
        .await
        .unwrap();
    give_access(&pool, workspace_id, &book, member_id).await;

    let mut deals = Vec::new();
    for session in [&of_bia, &of_bia, &of_caio] {
        let name = "Cliente Inventado";
        let contact = customer_ownership::register(&router, session, name, Some("me")).await;
        let card = json!({ "contact_id": contact, "property_title": "Casa Inventada" });
        let (status, deal) = call(&router, session, "POST", "/api/deals", card).await;
        assert_eq!(status, 201, "{deal}");
        let id = deal["data"]["id"].clone();
        let [mut closed, _] = closing(workspace_id, 910_000);
        closed.payload["deal_id"] = id.clone();
        publish(&app, &[closed]).await;
        deals.push(id);
    }
    dispatch_all(&app).await;
    let [own, left, of_a_colleague] = &deals[..] else {
        panic!("three deals");
    };
    let sql = "UPDATE customers.deals SET transferred_at = now() WHERE id = $1::uuid";
    let changed = sqlx::query(sql).bind(left.as_str().unwrap());
    assert_eq!(changed.execute(&pool).await.unwrap().rows_affected(), 1);

    let whole = |id: &Value| {
        json!({
            "id": id, "property_title": "Casa Inventada", "buyer_name": "Cliente Inventado",
            "can_open": true,
        })
    };
    let nothing = |id: &Value| json!({ "id": id, "property_title": null, "buyer_name": null, "can_open": false });
    for (session, colleague) in [
        (&of_bia, nothing(of_a_colleague)),
        (&of_ana, whole(of_a_colleague)),
    ] {
        let listed = list(&router, session, "to_review").await;
        assert_eq!(listed["meta"]["total"], 3);
        let rows = listed["data"].as_array().unwrap();
        for expected in [whole(own), nothing(left), colleague] {
            let mut read = rows.iter().map(|row| &row["deal"]);
            let read = read.find(|deal| deal["id"] == expected["id"]);
            assert_eq!(read, Some(&expected));
        }
    }
    app.close().await;
}
