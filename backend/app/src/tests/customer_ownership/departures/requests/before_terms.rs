use sqlx::Row;
use sqlx::types::time::Date;
use time::Duration as Days;

use super::on_leaving::{Before, Left, fields};
use super::*;
use crate::tests::account_closure::preview;
use crate::tests::suspended_accounts::script;
use crate::tests::terms::{IN_FORCE, assert_the_rest_is_closed, router_asking_for};

const TO_ANSWER: &str = "/api/me/requests-to-answer";

async fn waiting(router: &Router, session: &str) -> Vec<Value> {
    let (status, answer) = get_as(router, session, TO_ANSWER).await;
    assert_eq!(status, 200, "{answer}");
    let rows = answer["data"].as_array().unwrap().clone();
    assert_eq!(answer["meta"]["total"], rows.len());
    rows
}

async fn is_closed(router: &Router, session: &str, uri: &str) {
    let (status, answer) = get_as(router, session, uri).await;
    let code = &answer["error"]["code"];
    assert_eq!((status.as_u16(), code), (403, &json!("terms_outdated")));
}

async fn contest(router: &Router, session: &str, request: Uuid) -> (u16, Value) {
    let uri = format!("/api/erasure-requests/{request}/contest");
    let body = json!({ "reason": "Ainda atendo", "is_attached": false });
    call(router, session, "POST", &uri, body).await
}

async fn erased(pool: &PgPool, contact: Uuid) -> bool {
    sqlx::query_scalar("SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1")
        .bind(contact)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The agency, a customer of Bia and one of Caio, each with a request to erase open.
struct Contested {
    app: PgPool,
    agency: Uuid,
    people: [Person; 3],
    of_bia: (Uuid, Uuid),
    of_caio: (Uuid, Uuid),
    pending: Router,
}

impl Contested {
    async fn begin(pool: &PgPool) -> Self {
        let app = app_role_pool(pool).await;
        let router = router(app.clone());
        let (agency, people) = agency(pool).await;
        let of_ana = people[0].sign_in(&router).await;
        let mut asked = Vec::new();
        for (person, name) in [
            (&people[1], "Cliente da Bia"),
            (&people[2], "Cliente do Caio"),
        ] {
            let session = person.sign_in(&router).await;
            register(&router, &session, "Outra pessoa", Some("me")).await;
            let contact = register(&router, &session, name, Some("me")).await;
            let (status, answer) =
                erasure_requests::ask_to_erase(&router, &of_ana, contact, &fields(None)).await;
            assert_eq!(status, 201, "{answer}");
            asked.push((contact, id_of(&answer)));
        }
        Self {
            pending: router_asking_for(&app, IN_FORCE),
            app,
            agency,
            people,
            of_bia: asked[0],
            of_caio: asked[1],
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_broker_reads_and_contests_only_their_request_before_accepting(pool: PgPool) {
    let scene = Contested::begin(&pool).await;
    let router = &scene.pending;
    let [ana, bia, caio] = &scene.people;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(router).await,
        bia.sign_in(router).await,
        caio.sign_in(router).await,
    ];
    let ((contact, request), (lost, _)) = (scene.of_bia, scene.of_caio);
    let today = clock::business_date(clock::now());
    // Whole, so that a new field is decided here too.
    let shown = json!([{
        "id": request,
        "kind": "erasure",
        "customer_name": "Cliente da Bia",
        "block": null,
        "document_kind": null,
        "recorded_on": today.to_string(),
        "answer_until": (today + Days::days(5)).to_string(),
        "is_attached": false,
        "contest": {
            "workspace_id": scene.agency,
            "account_name": "Imobiliária Inventada",
            "reason": "A pessoa pediu"
        },
        "departure": null
    }]);
    assert_eq!(json!(waiting(router, &of_bia).await), shown);
    let none: [Value; 0] = [];
    assert_eq!(waiting(router, &of_ana).await, none, "whoever manages");

    assert_eq!(contest(router, &of_caio, request).await.0, 404);
    assert_eq!(contest(router, &of_ana, request).await.0, 403);
    assert_eq!(json!(waiting(router, &of_bia).await), shown);
    let (status, answer) = contest(router, &of_bia, request).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(waiting(router, &of_bia).await, none);
    let record = format!("/api/contacts/{contact}");
    for uri in ["/api/contacts", "/api/erasure-requests", record.as_str()] {
        is_closed(router, &of_bia, uri).await;
    }

    erasure_requests::days_later(&scene.app, 6).await;
    assert!(!erased(&pool, contact).await, "it was contested");
    assert!(erased(&pool, lost).await, "nobody contested it");
}

#[sqlx::test(migrations = false)]
async fn who_has_two_accounts_goes_to_the_one_that_asks_and_nothing_else_opens(pool: PgPool) {
    let scene = Contested::begin(&pool).await;
    let router = &scene.pending;
    let [ana, bia, _] = &scene.people;
    let own = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Conta da Bia', 'individual', 'cpf', '39053344705', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
    ] {
        let run = sqlx::query(sql).bind(own).bind(bia.user_id);
        run.execute(&pool).await.unwrap();
    }
    let session = bia.sign_in(router).await;
    let switch = async |id: Uuid| {
        let body = json!({ "workspace_id": id });
        call(router, &session, "PUT", "/api/active-workspace", body).await
    };
    let request = scene.of_bia.1;
    assert_eq!(switch(Uuid::now_v7()).await.0, 404);
    for account in [own, scene.agency] {
        assert_eq!(
            switch(account).await,
            (200, json!({ "data": { "id": account } }))
        );
        assert_the_rest_is_closed(&pool, router, &session).await;
        let rows = waiting(router, &session).await;
        assert_eq!(rows.len(), 1, "in whichever account is active");
        assert_eq!(rows[0]["contest"]["workspace_id"], json!(scene.agency));
        let expected = if account == own { 403 } else { 204 };
        assert_eq!(contest(router, &session, request).await.0, expected);
    }
    assert!(waiting(router, &session).await.is_empty());

    let accepted = crate::tests::router(scene.app.clone());
    let of_ana = ana.sign_in(&accepted).await;
    let body = json!({ "workspace_id": scene.agency });
    let (_, whole) = call(&accepted, &of_ana, "PUT", "/api/active-workspace", body).await;
    assert_eq!(whole["data"]["role"], "owner");
    assert!(whole["data"]["permissions"].is_array());
}

#[sqlx::test(migrations = false)]
async fn what_the_person_can_no_longer_answer_is_not_listed(pool: PgPool) {
    let scene = Contested::begin(&pool).await;
    let router = &scene.pending;
    let caio = &scene.people[2];
    let session = caio.sign_in(router).await;
    let request = scene.of_caio.1;
    for (change, back) in [
        (
            "UPDATE auth.workspaces SET suspended_at = now()",
            "UPDATE auth.workspaces SET suspended_at = NULL",
        ),
        (
            "UPDATE customers.erasure_requests SET contest_until = contest_until - 6",
            "UPDATE customers.erasure_requests SET contest_until = contest_until + 6",
        ),
        (
            "UPDATE auth.members SET deleted_at = now() WHERE role = 'broker'",
            "UPDATE auth.members SET deleted_at = NULL",
        ),
    ] {
        assert_eq!(waiting(router, &session).await.len(), 1, "{change}");
        sqlx::query(change).execute(&pool).await.unwrap();
        assert!(waiting(router, &session).await.is_empty(), "{change}");
        let (status, answer) = contest(router, &session, request).await;
        assert_ne!(status, 204, "{change}: {answer}");
        sqlx::query(back).execute(&pool).await.unwrap();
    }
    let of_role = async |role: &str| {
        let change = "UPDATE auth.members SET role = $1 WHERE user_id = $2";
        let change = sqlx::query(change).bind(role).bind(caio.user_id);
        assert_eq!(change.execute(&pool).await.unwrap().rows_affected(), 1);
    };
    // Still in the account, and without customer:write.
    of_role("finance").await;
    assert!(waiting(router, &session).await.is_empty());
    assert_eq!(contest(router, &session, request).await.0, 403);
    of_role("broker").await;
    assert_eq!(waiting(router, &session).await.len(), 1);
    assert_eq!(contest(router, &session, request).await.0, 204);
}

#[sqlx::test(migrations = false)]
async fn who_left_reads_and_answers_before_accepting(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    let [_, bia, caio] = &asked.people;
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    let router = router_asking_for(&asked.app, IN_FORCE);
    let [of_bia, of_caio] = [bia.sign_in(&router).await, caio.sign_in(&router).await];
    let page = asked.departure_of(bia).await;
    let departure = page.split('/').nth(3).unwrap();
    let today = clock::business_date(clock::now());
    let rows = waiting(&router, &of_bia).await;
    let request = rows[0]["id"].as_str().unwrap();
    let shown = |has_properties: bool| {
        json!([{
            "id": request,
            "kind": "erasure",
            "customer_name": "Cliente I.",
            "block": null,
            "document_kind": null,
            "recorded_on": today.to_string(),
            "answer_until": (today + Days::days(10)).to_string(),
            "is_attached": false,
            "contest": null,
            "departure": {
                "departure_id": departure,
                "agency_name": "Imobiliária Inventada",
                "note": null,
                "has_arrived": false,
                "is_held": false,
                "was_removed": false,
                "contested_before": false,
                "has_own_erasure_request": false,
                "has_properties": has_properties
            }
        }])
    };
    assert_eq!(json!(rows), shown(false));
    owned_properties::leaves_with_bia(&asked, false).await;
    assert_eq!(json!(waiting(&router, &of_bia).await), shown(true));

    assert!(waiting(&router, &of_caio).await.is_empty());
    let uri = format!("{page}/{request}/answer");
    let body = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let of_another = call(&router, &of_caio, "POST", &uri, body.clone()).await;
    assert_eq!(of_another.0, 404);
    let wrong = json!({ "answer": "done", "current_password": "errada" });
    assert_eq!(call(&router, &of_bia, "POST", &uri, wrong).await.0, 422);
    let (status, answer) = call(&router, &of_bia, "POST", &uri, body).await;
    assert_eq!(status, 200, "{answer}");
    assert!(waiting(&router, &of_bia).await.is_empty());
    let departure = format!("/api/departures/{departure}");
    for closed in ["/api/departures", departure.as_str(), page.as_str()] {
        is_closed(&router, &of_bia, closed).await;
    }

    asked.settle(0).await;
    asked.settle(30).await;
    assert!(asked.copies().await.ends_with("waits 1"), "it was answered");
}

#[sqlx::test(migrations = false)]
async fn who_arrived_and_a_correction_have_no_term_and_are_answered_before_accepting(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, caio] = &asked.people;
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    asked.ask_to_erase(CPFS[0]).await;
    let uri = asked.found(CPFS[1]).await;
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, correction).await;
    assert_eq!(status, 204, "{answer}");

    let router = router_asking_for(&asked.app, IN_FORCE);
    let done = json!({ "answer": "done", "current_password": PASSWORD, "saw_arrival": true });
    let contested = json!({ "answer": "contested", "reason": "Ainda atendo" });
    for (person, kind, note, has_arrived, answers) in [
        (
            bia,
            "erasure",
            Value::Null,
            true,
            [(&done, 409), (&contested, 200)],
        ),
        (
            caio,
            "correction",
            json!("O telefone"),
            false,
            [(&contested, 422), (&done, 200)],
        ),
    ] {
        let session = person.sign_in(&router).await;
        let rows = waiting(&router, &session).await;
        assert_eq!(rows.len(), 1, "{kind}");
        let (shown, departure) = (&rows[0], &rows[0]["departure"]);
        assert_eq!(shown["kind"], kind);
        assert_eq!(shown["answer_until"], Value::Null, "{kind}");
        assert_eq!(departure["note"], note);
        assert_eq!(departure["has_arrived"], has_arrived, "{kind}");
        let page = asked.departure_of(person).await;
        let uri = format!("{page}/{}/answer", shown["id"].as_str().unwrap());
        for (body, expected) in answers {
            let (status, answer) = call(&router, &session, "POST", &uri, body.clone()).await;
            assert_eq!(status, expected, "{kind}: {answer}");
        }
        assert!(waiting(&router, &session).await.is_empty(), "{kind}");
    }
}

/// The agency erases and answers in one step, so nothing already erased waits here.
#[sqlx::test(migrations = false)]
async fn what_the_agency_erased_leaves_the_list(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let router = router_asking_for(&left.asked.app, IN_FORCE);
    let session = left.bia().sign_in(&router).await;
    let rows = waiting(&router, &session).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["departure"]["is_held"], true);
    // Past the latest day to answer, which is the fifteenth.
    left.agency_settles(16).await;
    assert_eq!(left.status().await, "applied");
    let read = left.asked.read(left.bia()).await;
    assert_eq!(
        [&read["answer"], &read["was_applied"]],
        [&json!("expired"), &json!(true)]
    );
    assert!(waiting(&router, &session).await.is_empty());
}

/// How many requests the preview of the suspension of the account of `person` counts, and the nearest term.
async fn counted_for(asked: &Asked, person: &Person) -> (i64, Option<Date>) {
    let account: Uuid = sqlx::query_scalar(
        "SELECT workspace_id FROM auth.members WHERE user_id = $1 AND kind = 'individual'",
    )
    .bind(person.user_id)
    .fetch_one(&asked.pool)
    .await
    .unwrap();
    let sql = preview(&script("suspend", account));
    let row = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_one(&asked.pool)
        .await
        .unwrap();
    (row.get("open_requests_to_erase"), row.get("nearest_term"))
}

#[sqlx::test(migrations = false)]
async fn the_preview_of_a_suspension_counts_what_the_owner_has_to_answer(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, _] = &asked.people;
    asked.copy().await;
    asked.open_account(bia).await;
    assert_eq!(counted_for(&asked, bia).await, (0, None));
    let uri = asked.found(CPFS[0]).await;
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let told = call(&asked.router, &asked.of_ana, "POST", &uri, correction).await;
    assert_eq!(told.0, 204);
    assert_eq!(counted_for(&asked, bia).await, (0, None));
    // Of a customer of Bia and of one of Caio.
    for number in CPFS {
        asked.ask_to_erase(number).await;
    }

    let session = bia.sign_in(&asked.router).await;
    let today = clock::business_date(clock::now());
    // The day follows the one of the page, however the e-mail and a hold moved it.
    for (change, days) in [
        ("told_at = told_at", 10),
        ("answer_until = answer_until - 9, told_at = NULL", 3),
        ("told_at = now() - interval '2 days'", 1),
        ("answer_at_most = answer_until + 1, told_at = now()", 2),
    ] {
        let sql =
            format!("UPDATE customers.departure_requests SET {change} WHERE kind = 'erasure'");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&asked.pool)
            .await
            .unwrap();
        let rows = waiting(&asked.router, &session).await;
        let erasure = rows.iter().find(|row| row["kind"] == "erasure").unwrap();
        let (count, day) = counted_for(&asked, bia).await;
        assert_eq!(
            (count, day),
            (1, Some(today + Days::days(days))),
            "{change}"
        );
        assert_eq!(erasure["answer_until"], json!(day.unwrap().to_string()));
    }

    for (held, count) in [(true, 0), (false, 1)] {
        let sql = format!(
            "UPDATE customers.departure_requests SET waits_for_hold = {held} WHERE kind = 'erasure'"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&asked.pool)
            .await
            .unwrap();
        assert_eq!(counted_for(&asked, bia).await.0, count, "{held}");
    }
    asked.arrive().await;
    assert_eq!(counted_for(&asked, bia).await, (1, None));

    let page = asked.departure_of(bia).await;
    let rows = waiting(&asked.router, &session).await;
    let erasure = rows.iter().find(|row| row["kind"] == "erasure").unwrap();
    let uri = format!("{page}/{}/answer", erasure["id"].as_str().unwrap());
    let answer = json!({ "answer": "contested", "reason": "Ainda atendo" });
    assert_eq!(
        call(&asked.router, &session, "POST", &uri, answer).await.0,
        200
    );
    assert_eq!(counted_for(&asked, bia).await, (0, None));
}
