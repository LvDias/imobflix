use super::erasure_requests::{ask_to_erase, days_later, rental_ended, rental_of};
use super::*;

pub(super) async fn complete(router: &Router, session: &str, number: &str) -> Uuid {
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

pub(super) async fn sale_of(router: &Router, session: &str, contact: Uuid) -> Uuid {
    let sale = json!({ "contact_id": contact, "property_title": "Casa Inventada" });
    create(router, session, "/api/deals", sale).await
}

pub(super) async fn shown_in(router: &Router, session: &str, sale: Uuid) -> Value {
    let (_, deal) = get_as(router, session, &format!("/api/deals/{sale}")).await;
    deal["data"]["erasure_request_ids"].clone()
}

pub(super) async fn close(router: &Router, session: &str, sale: Uuid) {
    let shown = shown_in(router, session, sale).await;
    close_showing(router, session, sale, shown).await;
}

/// The date typed is before the request: only when it was recorded counts.
async fn close_showing(router: &Router, session: &str, sale: Uuid, shown: Value) {
    let body = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10",
        "erasure_request_ids": shown,
    });
    on_deal(router, session, sale, "close", body).await;
}

pub(super) async fn reopen(router: &Router, session: &str, sale: Uuid) {
    let [stage, _] = stages_of(router, session).await;
    let body = json!({ "stage_id": stage, "reason": "Voltou atrás" });
    on_deal(router, session, sale, "reopen", body).await;
}

pub(super) async fn ask(router: &Router, session: &str, contact: Uuid) -> Uuid {
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let (status, answer) = ask_to_erase(router, session, contact, &fields).await;
    assert_eq!(status, 201, "{answer}");
    id_of(&answer)
}

pub(super) async fn read(router: &Router, session: &str) -> Value {
    let (status, listed) = get_as(router, session, "/api/erasure-requests").await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    listed["data"][0].clone()
}

pub(super) fn unanswered(request: &Value) -> Vec<Value> {
    let closings = request["closings"].as_array().unwrap().iter();
    let waiting = closings.filter(|closing| closing["is_confirmed"] == json!(false));
    waiting.map(|row| row["closing_id"].clone()).collect()
}

pub(super) async fn answer(
    router: &Router,
    session: &str,
    request: Uuid,
    body: Value,
) -> (u16, Value) {
    let uri = format!("/api/erasure-requests/{request}/closing-answer");
    call(router, session, "POST", &uri, body).await
}

pub(super) async fn is_erased(pool: &PgPool, contact: Uuid) -> bool {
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
    assert_eq!(shown_in(&router, &of_ana, sale).await, json!([request]));
    assert_eq!(shown_in(&router, &of_bia, sale).await, json!([]));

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
    let seen = read(&router, &of_ana).await;
    assert_eq!(seen["retained_until"], Value::Null, "the days still run");
    assert_eq!(seen["kept_by"], Value::Null);
    assert_eq!(told(&pool, "erasure_retained").await, 0);
    days_later(&app, 40).await;
    assert!(!is_erased(&pool, contact).await);
    assert_eq!(told(&pool, "erasure_retained").await, 1);
    let seen = read(&router, &of_ana).await;
    assert!(seen["retained_until"].is_string());
    assert_eq!(seen["kept_by"], "deal");
    let of_broker = read(&router, &of_bia).await;
    assert_eq!(of_broker["retained_until"], seen["retained_until"]);
    assert_eq!(of_broker["kept_by"], Value::Null);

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
    assert_eq!(shown_in(&router, &of_ana, sale).await, json!([]));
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
        let seen = read(&router, &of_ana).await;
        let kept_anyway = (!turns_into_yes).then_some("2031-01-10");
        assert_eq!(seen["kept_anyway_until"], json!(kept_anyway));
        let ids = unanswered(&seen);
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

#[sqlx::test(migrations = false)]
async fn a_closing_nobody_confirmed_does_not_keep_the_data_from_a_later_request(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    for (number, is_reopened, is_confirmed) in [
        ("52998224725", true, false),
        ("15350946056", false, false),
        ("11144477735", false, true),
    ] {
        let contact = complete(&router, &of_bia, number).await;
        let sale = sale_of(&router, &of_bia, contact).await;
        let request = ask(&router, &of_ana, contact).await;
        let contest = json!({ "reason": "Ela não pediu", "is_attached": false });
        let uri = format!("/api/erasure-requests/{request}");
        let (status, _) = call(&router, &of_bia, "POST", &format!("{uri}/contest"), contest).await;
        assert_eq!(status, 204);
        close(&router, &of_bia, sale).await;
        if is_reopened {
            reopen(&router, &of_bia, sale).await;
        }
        if is_confirmed {
            let ids = unanswered(&read(&router, &of_ana).await);
            let yes = json!({ "keeps_data": true, "closing_ids": ids });
            assert_eq!(answer(&router, &of_ana, request, yes).await.0, 204);
            let cancel = format!("{uri}/cancel");
            let (status, _) = call(&router, &of_ana, "POST", &cancel, Value::Null).await;
            assert_eq!(status, 204);
        } else {
            days_later(&app, 11).await;
            days_later(&app, 11).await;
            assert_eq!(read(&router, &of_ana).await["status"], "fallen");
        }

        let fields: [(&str, &[u8]); 3] = [
            ("reason", b"A pessoa pediu"),
            ("current_password", PASSWORD.as_bytes()),
            ("file", b"%PDF-1.7 pedido"),
        ];
        let (status, answered) = ask_to_erase(&router, &of_ana, contact, &fields).await;
        if is_confirmed {
            assert_eq!(status, 200, "{answered}");
            continue;
        }
        assert_eq!(status, 201, "{answered}");
        let seen = read(&router, &of_ana).await;
        assert_eq!(seen["waits_for_answer"], json!(!is_reopened));
        assert_eq!(unanswered(&seen).len(), usize::from(!is_reopened));
        days_later(&app, 6).await;
        assert_eq!(is_erased(&pool, contact).await, is_reopened);
    }
}

#[sqlx::test(migrations = false)]
async fn closing_confirms_only_the_requests_the_page_showed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let contact = complete(&router, &of_bia, "52998224725").await;
    let sale = sale_of(&router, &of_bia, contact).await;
    let request = ask(&router, &of_ana, contact).await;
    for shown in [json!([]), Value::Null] {
        close_showing(&router, &of_ana, sale, shown).await;
        let ids = unanswered(&read(&router, &of_ana).await);
        assert_eq!(ids.len(), 1);
        let yes = json!({ "keeps_data": true, "closing_ids": ids });
        assert_eq!(answer(&router, &of_ana, request, yes).await.0, 204);
        reopen(&router, &of_ana, sale).await;
    }
    let told_herself: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers.owner_notices WHERE kind = 'erasure_question' \
         AND member_id = $1 AND actor_member_id IS NULL",
    )
    .bind(member_of(&pool, &ana).await)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(told_herself, 2);

    let uri = format!("/api/deals/{sale}");
    let people = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let share = with_version(&router, &of_bia, &uri, json!({ "assignee_ids": people })).await;
    let (status, answered) = call(&router, &of_bia, "PATCH", &uri, share).await;
    assert_eq!(status, 200, "{answered}");
    assert_eq!(shown_in(&router, &of_caio, sale).await, json!([]));
    for session in [&of_bia, &of_caio] {
        close_showing(&router, session, sale, json!([request])).await;
        assert_eq!(unanswered(&read(&router, &of_ana).await).len(), 1);
        reopen(&router, &of_ana, sale).await;
    }

    let fields: [(&str, &[u8]); 3] = [
        ("reason", b"Um item"),
        ("current_password", PASSWORD.as_bytes()),
        ("block", b"rg"),
    ];
    let (status, answered) = ask_to_erase(&router, &of_ana, contact, &fields).await;
    assert_eq!(
        status, 200,
        "a closing confirmed and then reopened keeps the data from a new request: {answered}"
    );
    assert_eq!(answered["data"]["id"], Value::Null);

    let contact = complete(&router, &of_bia, "15350946056").await;
    let sale = sale_of(&router, &of_bia, contact).await;
    ask(&router, &of_ana, contact).await;
    let shown = shown_in(&router, &of_ana, sale).await;
    let (status, answered) = ask_to_erase(&router, &of_ana, contact, &fields).await;
    assert_eq!(status, 201, "{answered}");
    close_showing(&router, &of_ana, sale, shown).await;
    let (_, listed) = get_as(&router, &of_ana, "/api/erasure-requests").await;
    let waits = [0, 1].map(|row| listed["data"][row]["waits_for_answer"].clone());
    assert_eq!(waits, [json!(true), json!(false)]);
}

#[sqlx::test(migrations = false)]
async fn a_yes_never_confirms_a_deal_closed_at_the_same_moment(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = complete(&router, &of_bia, "52998224725").await;
    let [first, second] = [
        sale_of(&router, &of_bia, contact).await,
        sale_of(&router, &of_bia, contact).await,
    ];
    let request = ask(&router, &of_ana, contact).await;
    close(&router, &of_bia, first).await;
    let ids = unanswered(&read(&router, &of_ana).await);
    let yes = json!({ "keeps_data": true, "closing_ids": ids });

    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let answering = async {
        wait_for_a_lock(&pool).await;
        answer(&router, &of_ana, request, yes).await
    };
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let ((), answered, ()) = tokio::join!(close(&router, &of_bia, second), answering, release);
    let code = &answered.1["error"]["code"];
    assert_eq!((answered.0, code), (409, &json!("conflict")));
    assert_eq!(unanswered(&read(&router, &of_ana).await).len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_last_person_who_can_answer_is_never_demoted_before_the_answer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, _, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let caio_uri = format!("/api/members/{}", member_of(&pool, &caio).await);
    let role = async |role: &str| {
        let body = json!({ "role": role });
        call(&router, &of_ana, "PATCH", &caio_uri, body).await.0
    };
    assert_eq!(role("admin").await, 200);
    let of_caio = caio.sign_in(&router).await;
    let contact = complete(&router, &of_ana, "52998224725").await;
    let sale = sale_of(&router, &of_ana, contact).await;
    let request = ask(&router, &of_caio, contact).await;
    close(&router, &of_ana, sale).await;
    let ids = unanswered(&read(&router, &of_caio).await);
    let yes = json!({ "keeps_data": true, "closing_ids": ids });

    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.members FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let (answered, demoted, ()) = tokio::join!(
        answer(&router, &of_caio, request, yes),
        role("broker"),
        release
    );
    assert_eq!(answered.0, 204, "{}", answered.1);
    assert!([200, 409].contains(&demoted), "{demoted}");
}

#[sqlx::test(migrations = false)]
async fn a_no_says_until_when_a_deal_closed_before_the_request_keeps_the_data(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = complete(&router, &of_bia, "52998224725").await;
    let [earlier, later] = [
        sale_of(&router, &of_bia, contact).await,
        sale_of(&router, &of_bia, contact).await,
    ];
    ask(&router, &of_ana, contact).await;
    close(&router, &of_bia, earlier).await;
    // As if it had closed before the request, which the API would then not open.
    let closed_at = async |at: &str| {
        sqlx::query(
            "UPDATE customers.activities SET occurred_at = $2::timestamptz \
             WHERE deal_id = $1 AND kind = 'deal_closed'",
        )
        .bind(earlier)
        .bind(at)
        .execute(&pool)
        .await
        .unwrap();
    };
    closed_at("2026-06-01T12:00:00Z").await;
    for sql in [
        "DELETE FROM customers.erasure_closings",
        "UPDATE customers.erasure_requests SET question_since = NULL, question_told_on = NULL",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    assert_eq!(
        read(&router, &of_ana).await["kept_anyway_until"],
        Value::Null,
        "only while there is a question"
    );

    close(&router, &of_bia, later).await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(unanswered(&seen).len(), 1);
    assert_eq!(seen["kept_anyway_until"], json!("2031-01-10"));
    assert_eq!(seen["kept_by"], "deal");
    let of_broker = read(&router, &of_bia).await;
    assert_eq!(of_broker["waits_for_answer"], json!(true));
    assert_eq!(of_broker["kept_anyway_until"], Value::Null);
    assert_eq!(of_broker["kept_by"], Value::Null);

    reopen(&router, &of_bia, earlier).await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(
        seen["kept_anyway_until"],
        json!("2031-06-01"),
        "reopened, it still holds from its last closing"
    );
    // The five years count on it: no line of the history is ever removed.
    let line = "SELECT id FROM customers.activities WHERE deal_id = $1 AND kind = 'deal_closed'";
    let line: Uuid = sqlx::query_scalar(line)
        .bind(earlier)
        .fetch_one(&pool)
        .await
        .unwrap();
    let line = format!("/api/activities/{line}");
    let (status, answer) = call(&router, &of_ana, "DELETE", &line, Value::Null).await;
    assert_eq!(status, 404, "{answer}");
    let other = register(&router, &of_bia, "Outra cliente", Some("me")).await;
    let uri = format!("/api/deals/{earlier}");
    let without_them = json!({ "parties": [{ "contact_id": other, "role": "buyer" }] });
    let without_them = with_version(&router, &of_bia, &uri, without_them).await;
    let (status, answer) = call(&router, &of_bia, "PATCH", &uri, without_them).await;
    assert_eq!(status, 200, "{answer}");
    let seen = read(&router, &of_ana).await;
    assert_eq!(
        seen["kept_anyway_until"],
        json!("2031-06-01"),
        "taken out of the deal, the customer is still in its closing"
    );
    closed_at("2020-06-01T12:00:00Z").await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(seen["kept_anyway_until"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_question_says_that_it_is_a_rental_that_keeps_the_data_anyway(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = complete(&router, &of_bia, "52998224725").await;
    let sale = sale_of(&router, &of_bia, contact).await;
    ask(&router, &of_ana, contact).await;
    rental_of(&pool, workspace_id, contact).await;
    rental_ended(&pool, Some(4)).await;
    assert_eq!(read(&router, &of_ana).await["kept_by"], Value::Null);

    close(&router, &of_bia, sale).await;
    let seen = read(&router, &of_ana).await;
    assert_eq!(seen["retained_until"], Value::Null);
    assert!(seen["kept_anyway_until"].is_string(), "{seen}");
    assert_eq!(seen["kept_by"], "ended_rental");
    assert_eq!(read(&router, &of_bia).await["kept_by"], Value::Null);

    // In force there is no date, and only who manages the agency reads why nothing is erased.
    rental_ended(&pool, None).await;
    for (session, kept_by) in [(&of_ana, json!("rental_in_force")), (&of_bia, Value::Null)] {
        let seen = read(&router, session).await;
        assert_eq!(seen["kept_anyway_until"], Value::Null);
        assert_eq!(seen["kept_by"], kept_by);
    }
    app.close().await;
}

/// The no to the closed deal does not erase who is in a rental, and there is no date to tell.
#[sqlx::test(migrations = false)]
async fn a_no_about_the_deal_still_waits_for_the_rental(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = complete(&router, &of_bia, "52998224725").await;
    let sale = sale_of(&router, &of_bia, contact).await;
    let request = ask(&router, &of_ana, contact).await;
    rental_of(&pool, workspace_id, contact).await;
    close(&router, &of_bia, sale).await;
    sqlx::query("UPDATE customers.erasure_requests SET contest_until = contest_until - 10")
        .execute(&pool)
        .await
        .unwrap();
    let ids = unanswered(&read(&router, &of_ana).await);
    let no = json!({ "keeps_data": false, "closing_ids": ids, "current_password": PASSWORD });
    assert_eq!(answer(&router, &of_ana, request, no).await.0, 204);
    for (years_ago, kept_by, notices) in
        [(None, "rental_in_force", 0), (Some(4), "ended_rental", 1)]
    {
        rental_ended(&pool, years_ago).await;
        days_later(&app, 0).await;
        assert!(!is_erased(&pool, contact).await, "{kept_by}");
        let seen = read(&router, &of_ana).await;
        assert_eq!(seen["kept_by"], kept_by);
        assert_eq!(seen["retained_until"].is_string(), years_ago.is_some());
        assert_eq!(told(&pool, "erasure_retained").await, notices);
    }
    rental_ended(&pool, Some(5)).await;
    days_later(&app, 0).await;
    assert!(is_erased(&pool, contact).await);
}

#[sqlx::test(migrations = false)]
async fn an_answer_after_the_days_to_contest_says_at_once_until_when_the_data_is_kept(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let mut notices = 0;
    // A no with another closing that keeps the data, and a contest that still waits for the document.
    for (number, keeps_data, is_contested) in [
        ("52998224725", true, false),
        ("15350946056", false, false),
        ("11144477735", true, true),
    ] {
        let contact = complete(&router, &of_bia, number).await;
        let [first, second] = [
            sale_of(&router, &of_bia, contact).await,
            sale_of(&router, &of_bia, contact).await,
        ];
        let request = ask(&router, &of_ana, contact).await;
        if is_contested {
            let contest = json!({ "reason": "Ela não pediu", "is_attached": false });
            let uri = format!("/api/erasure-requests/{request}/contest");
            let (status, _) = call(&router, &of_bia, "POST", &uri, contest).await;
            assert_eq!(status, 204);
        }
        if !keeps_data {
            close(&router, &of_ana, first).await;
        }
        close(&router, &of_bia, second).await;
        sqlx::query(
            "UPDATE customers.erasure_requests SET contest_until = contest_until - 10 WHERE id = $1",
        )
        .bind(request)
        .execute(&pool)
        .await
        .unwrap();
        let ids = unanswered(&read(&router, &of_ana).await);
        let body = json!({
            "keeps_data": keeps_data, "closing_ids": ids, "current_password": PASSWORD,
        });
        assert_eq!(answer(&router, &of_ana, request, body).await.0, 204);

        let kept = (!is_contested).then_some("2031-01-10");
        for reader in [&of_ana, &of_bia] {
            let seen = read(&router, reader).await;
            assert_eq!(seen["id"], json!(request));
            assert_eq!(seen["retained_until"], json!(kept), "{seen}");
        }
        notices += i64::from(!is_contested);
        assert_eq!(told(&pool, "erasure_retained").await, notices);
        days_later(&app, 1).await;
        assert_eq!(told(&pool, "erasure_retained").await, notices, "only once");
        assert!(!is_erased(&pool, contact).await);
        if is_contested {
            continue;
        }

        // The other answer, about a new closing or changing the no, keeps the same date.
        if keeps_data {
            let third = sale_of(&router, &of_bia, contact).await;
            close(&router, &of_bia, third).await;
        }
        let ids = unanswered(&read(&router, &of_ana).await);
        assert_eq!(ids.len(), 1);
        let body = json!({
            "keeps_data": !keeps_data, "closing_ids": ids, "current_password": PASSWORD,
        });
        assert_eq!(answer(&router, &of_ana, request, body).await.0, 204);
        let seen = read(&router, &of_ana).await;
        assert_eq!(seen["retained_until"], json!(kept), "{seen}");
        assert_eq!(told(&pool, "erasure_retained").await, notices, "same date");
    }
}
