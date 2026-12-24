use super::erasure_requests::{ask_to_erase, days_later};
use super::*;

async fn complete(router: &Router, session: &str, number: &str) -> Uuid {
    let contact = register(router, session, "Cliente", Some("me")).await;
    let uri = format!("/api/contacts/{contact}");
    let rest = json!({
        "document": { "type": "cpf", "value": number }, "rg": "1234567", "zip_code": "74000000", "number": "10",
        "street": "Rua das Flores", "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let rest = with_version(router, session, &uri, rest).await;
    let (status, answer) = call(router, session, "PATCH", &uri, rest).await;
    assert_eq!(status, 200, "{answer}");
    contact
}

async fn sale_of(router: &Router, session: &str, contact: Uuid) -> Uuid {
    let sale = json!({ "contact_id": contact, "property_title": "Casa Inventada" });
    create(router, session, "/api/deals", sale).await
}

/// The date typed is before the request: only when it was recorded counts.
async fn close(router: &Router, session: &str, sale: Uuid) {
    let body = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10",
    });
    on_deal(router, session, sale, "close", body).await;
}

async fn reopen(router: &Router, session: &str, sale: Uuid) {
    let [stage, _] = stages_of(router, session).await;
    let body = json!({ "stage_id": stage, "reason": "Voltou atrás" });
    on_deal(router, session, sale, "reopen", body).await;
}

async fn ask(router: &Router, session: &str, contact: Uuid) -> Uuid {
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let (status, answer) = ask_to_erase(router, session, contact, &fields).await;
    assert_eq!(status, 201, "{answer}");
    id_of(&answer)
}

async fn read(router: &Router, session: &str) -> Value {
    let (status, listed) = get_as(router, session, "/api/erasure-requests").await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    listed["data"][0].clone()
}

fn unanswered(request: &Value) -> Vec<Value> {
    let closings = request["closings"].as_array().unwrap().iter();
    let waiting = closings.filter(|closing| closing["is_confirmed"] == json!(false));
    waiting.map(|row| row["closing_id"].clone()).collect()
}

async fn answer(router: &Router, session: &str, request: Uuid, body: Value) -> (u16, Value) {
    let uri = format!("/api/erasure-requests/{request}/closing-answer");
    call(router, session, "POST", &uri, body).await
}

async fn is_erased(pool: &PgPool, contact: Uuid) -> bool {
    sqlx::query_scalar("SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1")
        .bind(contact)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn told(pool: &PgPool, kind: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM customers.owner_notices WHERE kind = $1")
        .bind(kind)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_deal_closed_after_the_request_waits_for_an_answer_and_silence_erases_nothing(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = complete(&router, &of_bia, "52998224725").await;
    let sale = sale_of(&router, &of_bia, contact).await;
    let request = ask(&router, &of_ana, contact).await;
    let warned = async |session: &str| {
        let (_, deal) = get_as(&router, session, &format!("/api/deals/{sale}")).await;
        deal["data"]["closing_keeps_data"].clone()
    };
    assert_eq!(warned(&of_ana).await, json!(true));
    assert_eq!(warned(&of_bia).await, json!(false));

    close(&router, &of_bia, sale).await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(seen["can_answer_closing"], json!(true));
    let of_broker = read(&router, &of_bia).await;
    assert_eq!(of_broker["waits_for_answer"], json!(true));
    let hidden = [&of_broker["closings"], &of_broker["waiting_since"]];
    assert_eq!(hidden, [&json!([]), &Value::Null]);
    assert_eq!(told(&pool, "erasure_question").await, 1);
    for (days, notices) in [(4, 1), (5, 2), (5, 2), (10, 3), (30, 4)] {
        days_later(&app, days).await;
        assert_eq!(told(&pool, "erasure_question").await, notices, "{days}");
    }
    assert!(!is_erased(&pool, contact).await);

    let ids = unanswered(&seen);
    let yes = json!({ "keeps_data": true, "closing_ids": ids });
    assert_eq!(answer(&router, &of_bia, request, yes.clone()).await.0, 403);
    let blind = json!({ "keeps_data": true, "closing_ids": [] });
    assert_eq!(answer(&router, &of_ana, request, blind).await.0, 409);
    assert_eq!(answer(&router, &of_ana, request, yes).await.0, 204);
    days_later(&app, 40).await;
    assert!(!is_erased(&pool, contact).await);
    assert_eq!(told(&pool, "erasure_retained").await, 1);
    assert!(read(&router, &of_ana).await["retained_until"].is_string());

    reopen(&router, &of_bia, sale).await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(
        (&seen["closings"], &seen["retained_until"]),
        (&json!([]), &Value::Null)
    );
    close(&router, &of_bia, sale).await;
    let ids = unanswered(&read(&router, &of_ana).await);
    let mut no = json!({ "keeps_data": false, "closing_ids": ids });
    let refused = answer(&router, &of_ana, request, no.clone()).await;
    assert_eq!(field_of(&refused), (422, Some("current_password")));
    no["current_password"] = json!(PASSWORD);
    assert_eq!(answer(&router, &of_ana, request, no).await.0, 204);
    days_later(&app, 4).await;
    assert!(!is_erased(&pool, contact).await, "the days to contest run");

    reopen(&router, &of_bia, sale).await;
    assert_eq!(warned(&of_ana).await, json!(false));
    close(&router, &of_ana, sale).await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(seen["waits_for_answer"], json!(false));
    assert_eq!(
        unanswered(&seen).len(),
        1,
        "a no covers what is closed later"
    );
    days_later(&app, 6).await;
    assert!(is_erased(&pool, contact).await);
    let steps: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'changes'->>'erasure_request' FROM kernel.outbox \
         WHERE payload->'changes'->>'erasure_request' ~ '^(closing|deal)_' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let expected = [
        "deal_closed",
        "closing_confirmed",
        "deal_reopened",
        "deal_closed",
        "closing_refused",
        "deal_reopened",
        "deal_closed",
    ];
    assert_eq!(steps, expected);
}

#[sqlx::test(migrations = false)]
async fn a_no_becomes_a_yes_and_never_undoes_what_a_manager_already_confirmed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    for (number, turns_into_yes) in [("52998224725", true), ("15350946056", false)] {
        let contact = complete(&router, &of_bia, number).await;
        let [first, second] = [
            sale_of(&router, &of_bia, contact).await,
            sale_of(&router, &of_bia, contact).await,
        ];
        let request = ask(&router, &of_ana, contact).await;
        if !turns_into_yes {
            close(&router, &of_ana, first).await;
            let seen = read(&router, &of_ana).await;
            assert_eq!(seen["closings"][0]["is_confirmed"], json!(true));
            assert_eq!(seen["waits_for_answer"], json!(false));
        }
        close(&router, &of_bia, second).await;
        let ids = unanswered(&read(&router, &of_ana).await);
        assert_eq!(ids.len(), 1);
        let no = json!({ "keeps_data": false, "closing_ids": ids, "current_password": PASSWORD });
        assert_eq!(answer(&router, &of_ana, request, no.clone()).await.0, 204);
        assert_eq!(answer(&router, &of_ana, request, no).await.0, 409);
        if turns_into_yes {
            let yes = json!({ "keeps_data": true, "closing_ids": ids });
            assert_eq!(answer(&router, &of_ana, request, yes).await.0, 204);
            assert_eq!(read(&router, &of_ana).await["refused_at"], Value::Null);
        }
        days_later(&app, 6).await;
        assert!(!is_erased(&pool, contact).await);
    }
}

#[sqlx::test(migrations = false)]
async fn the_last_person_who_can_answer_keeps_the_role_until_the_answer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let role = async |member: Uuid, role: &str| {
        let uri = format!("/api/members/{member}");
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, json!({ "role": role })).await;
        (status, answer["error"]["code"].clone())
    };
    assert_eq!(role(caio_id, "admin").await.0, 200);
    let of_caio = caio.sign_in(&router).await;
    let contact = complete(&router, &of_ana, "52998224725").await;
    let sale = sale_of(&router, &of_ana, contact).await;
    let request = ask(&router, &of_caio, contact).await;
    close(&router, &of_ana, sale).await;

    let ids = unanswered(&read(&router, &of_caio).await);
    let yes = json!({ "keeps_data": true, "closing_ids": ids });
    assert_eq!(answer(&router, &of_ana, request, yes.clone()).await.0, 403);
    assert_eq!(role(caio_id, "broker").await, (409, json!("refused")));
    assert_eq!(role(bia_id, "admin").await.0, 200);
    assert_eq!(role(caio_id, "broker").await.0, 200);
    assert_eq!(answer(&router, &of_caio, request, yes).await.0, 403);
    assert_eq!(
        read(&router, &of_ana).await["nobody_can_answer"],
        json!(false)
    );
    sqlx::query("UPDATE auth.members SET role = 'broker' WHERE id = $1")
        .bind(bia_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        read(&router, &of_ana).await["nobody_can_answer"],
        json!(true)
    );
}
