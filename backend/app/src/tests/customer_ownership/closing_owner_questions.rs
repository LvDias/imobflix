//! Closing a deal asks before it holds the request to erase an owner of the property, who may not be in it.

use super::closing_questions::{answer, ask, complete, is_erased, reopen, shown_in};
use super::erasure_requests::{ask_to_erase, days_later};
use super::*;
use crate::tests::agency_property_people::{Team, refused};
use crate::tests::deal_properties::{Call, spawn};
use crate::tests::property_side_requests::{CUSTOMER, in_order};

async fn sale_of(team: &Team, session: &str, buyer: Uuid, property: Uuid) -> Uuid {
    let sale = json!({ "contact_id": buyer, "property_id": property });
    create(&team.router, session, "/api/deals", sale).await
}

/// Rui, brought by who says so, owns a property that anybody in the agency sees.
async fn owned(team: &Team, brought_by: &str) -> (Uuid, Uuid) {
    let rui = team.customer(brought_by, "Rui Inventado").await;
    (rui, team.property("agency", team.bia_id, &[rui]).await)
}

fn closing(shown: &[Uuid]) -> Value {
    json!({
        "version": 1, "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10", "erasure_request_ids": shown,
    })
}

async fn close(team: &Team, session: &str, sale: Uuid, shown: &[Uuid]) -> (u16, Value) {
    let uri = format!("/api/deals/{sale}/close");
    team.call(session, "POST", &uri, closing(shown)).await
}

/// Each closing the request holds or asks about, and whether somebody confirmed it.
async fn asked(team: &Team, request: Uuid) -> Vec<(Uuid, bool)> {
    let rows = "SELECT closing_id, confirmed_at IS NOT NULL FROM customers.erasure_closings \
                WHERE request_id = $1 ORDER BY recorded_at";
    let rows = sqlx::query_as(rows).bind(request);
    rows.fetch_all(&team.pool).await.unwrap()
}

/// Whether it waits for an answer, and whether it has a day until which the data is kept.
async fn state(team: &Team, request: Uuid) -> (bool, bool) {
    let row = "SELECT question_since IS NOT NULL, retained_until IS NOT NULL \
               FROM customers.erasure_requests WHERE id = $1";
    let row = sqlx::query_as(row).bind(request);
    row.fetch_one(&team.pool).await.unwrap()
}

fn keeping(ids: &[(Uuid, bool)]) -> Value {
    let ids: Vec<Uuid> = ids.iter().map(|(id, _)| *id).collect();
    json!({ "keeps_data": true, "closing_ids": ids })
}

#[sqlx::test(migrations = false)]
async fn who_closes_is_told_nothing_of_the_request_of_an_owner(pool: PgPool) {
    let team = Team::new(&pool).await;
    // A colleague, who brought the owner, and the owner of the agency without having read the request.
    for (session, number) in [
        (&team.of_caio, "52998224725"),
        (&team.of_bia, "15350946056"),
        (&team.of_ana, "11144477735"),
    ] {
        let buyer = complete(&team.router, session, number).await;
        let mut answers = Vec::new();
        for is_asked in [true, false] {
            let (rui, property) = owned(&team, &team.of_bia).await;
            let sale = sale_of(&team, session, buyer, property).await;
            let request = match is_asked {
                true => Some(ask(&team.router, &team.of_ana, rui).await),
                false => None,
            };
            let closed = close(&team, session, sale, &[]).await;
            assert_eq!(closed.0, 200, "{}", closed.1);
            let deal = format!("/api/deals/{sale}");
            let (_, deal) = get_as(&team.router, session, &deal).await;
            assert_eq!(deal["data"]["erasure_request_ids"], json!([]));
            assert!(!deal.to_string().contains(&rui.to_string()), "{deal}");
            let history = "SELECT kind FROM customers.activities WHERE deal_id = $1 ORDER BY kind";
            let history = sqlx::query_scalar(history).bind(sale);
            let history: Vec<String> = history.fetch_all(&pool).await.unwrap();
            let closed = closed.1.to_string().replace(&sale.to_string(), "");
            answers.push((closed, history));
            if let Some(request) = request {
                let asked = asked(&team, request).await;
                assert!(matches!(asked[..], [(_, false)]), "{asked:?}");
                assert_eq!(state(&team, request).await, (true, false));
            }
        }
        assert_eq!(answers[0], answers[1]);
    }
    // Who brought the owner reads that the account has something to decide, and not what.
    let (_, listed) = get_as(&team.router, &team.of_bia, "/api/erasure-requests").await;
    for request in listed["data"].as_array().unwrap() {
        assert_eq!(request["waits_for_answer"], true);
        assert_eq!(request["closings"], json!([]));
    }
}

#[sqlx::test(migrations = false)]
async fn a_closing_keeps_the_data_of_an_owner_only_after_somebody_confirms(pool: PgPool) {
    let team = Team::new(&pool).await;
    let buyer = complete(&team.router, &team.of_caio, "52998224725").await;
    let mut requests = Vec::new();
    for what in ["silence", "yes", "no", "reopened"] {
        let (rui, property) = owned(&team, &team.of_bia).await;
        let sale = sale_of(&team, &team.of_caio, buyer, property).await;
        let request = ask(&team.router, &team.of_ana, rui).await;
        let closed = close(&team, &team.of_caio, sale, &[]).await;
        assert_eq!(closed.0, 200, "{}", closed.1);
        let mut body = keeping(&asked(&team, request).await);
        match what {
            "silence" => {}
            "reopened" => reopen(&team.router, &team.of_caio, sale).await,
            _ => {
                if what == "no" {
                    body["keeps_data"] = json!(false);
                    body["current_password"] = json!(PASSWORD);
                }
                let answered = answer(&team.router, &team.of_ana, request, body).await;
                assert_eq!(answered.0, 204, "{}", answered.1);
            }
        }
        let waits = what == "silence";
        assert_eq!(state(&team, request).await, (waits, false), "{what}");
        requests.push((what, rui, request));
    }
    // Closed before the request, it holds as always.
    let (rui, property) = owned(&team, &team.of_bia).await;
    let sale = sale_of(&team, &team.of_caio, buyer, property).await;
    let closed = close(&team, &team.of_caio, sale, &[]).await;
    assert_eq!(closed.0, 200, "{}", closed.1);
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let kept = ask_to_erase(&team.router, &team.of_ana, rui, &fields).await;
    assert_eq!(kept.0, 200, "{}", kept.1);

    days_later(&app_role_pool(&pool).await, 40).await;
    for (what, rui, request) in requests {
        let is_gone = matches!(what, "no" | "reopened");
        assert_eq!(is_erased(&pool, rui).await, is_gone, "{what}");
        let expected = (what == "silence", what == "yes");
        assert_eq!(state(&team, request).await, expected, "{what}");
    }
}

#[sqlx::test(migrations = false)]
async fn only_who_may_answer_reads_the_request_of_an_owner_before_closing(pool: PgPool) {
    let team = Team::new(&pool).await;
    let promoted = format!("/api/members/{}", team.caio_id);
    let role = json!({ "role": "admin" });
    let promoted = team.call(&team.of_ana, "PATCH", &promoted, role).await;
    assert_eq!(promoted.0, 200, "{}", promoted.1);
    let buyer = complete(&team.router, &team.of_bia, "52998224725").await;

    // Bia brought Rui: Ana reads the request and confirms it by closing.
    let (rui, property) = owned(&team, &team.of_bia).await;
    let sale = sale_of(&team, &team.of_bia, buyer, property).await;
    let request = ask(&team.router, &team.of_ana, rui).await;
    let read = shown_in(&team.router, &team.of_ana, sale).await;
    assert_eq!(read, json!([request]));
    let read = shown_in(&team.router, &team.of_bia, sale).await;
    assert_eq!(read, json!([]));
    let closed = close(&team, &team.of_ana, sale, &[request]).await;
    assert_eq!(closed.0, 200, "{}", closed.1);
    assert!(matches!(asked(&team, request).await[..], [(_, true)]));
    assert_eq!(state(&team, request).await, (false, false));

    // Ana brought this one: she does not read it, nor confirms it by sending its id.
    let (rui, property) = owned(&team, &team.of_ana).await;
    let sale = sale_of(&team, &team.of_bia, buyer, property).await;
    let request = ask(&team.router, &team.of_caio, rui).await;
    let read = shown_in(&team.router, &team.of_ana, sale).await;
    assert_eq!(read, json!([]));
    let read = shown_in(&team.router, &team.of_caio, sale).await;
    assert_eq!(read, json!([request]));
    let closed = close(&team, &team.of_ana, sale, &[request]).await;
    assert_eq!(closed.0, 200, "{}", closed.1);
    let waiting = asked(&team, request).await;
    assert!(matches!(waiting[..], [(_, false)]), "{waiting:?}");
    let yes = keeping(&waiting);
    let answered = answer(&team.router, &team.of_ana, request, yes.clone()).await;
    assert_eq!(answered.0, 403, "{}", answered.1);
    let answered = answer(&team.router, &team.of_caio, request, yes).await;
    assert_eq!(answered.0, 204, "{}", answered.1);

    // Who owns the property and also buys it is asked about once.
    let buyer = complete(&team.router, &team.of_bia, "15350946056").await;
    let property = team.property("agency", team.bia_id, &[buyer]).await;
    let sale = sale_of(&team, &team.of_bia, buyer, property).await;
    let request = ask(&team.router, &team.of_ana, buyer).await;
    let read = shown_in(&team.router, &team.of_ana, sale).await;
    assert_eq!(read, json!([request]));
    let closed = close(&team, &team.of_bia, sale, &[]).await;
    assert_eq!(closed.0, 200, "{}", closed.1);
    assert!(matches!(asked(&team, request).await[..], [(_, false)]));
}

#[sqlx::test(migrations = false)]
async fn a_deal_of_a_property_that_the_person_no_longer_sees_still_closes(pool: PgPool) {
    let team = Team::new(&pool).await;
    let buyer = complete(&team.router, &team.of_caio, "52998224725").await;
    let (rui, property) = owned(&team, &team.of_bia).await;
    let sale = sale_of(&team, &team.of_caio, buyer, property).await;
    let hidden = "UPDATE properties.properties SET belongs_to = 'captor' WHERE id = $1";
    let hidden = sqlx::query(hidden).bind(property).execute(&pool).await;
    hidden.unwrap();

    let closed = close(&team, &team.of_caio, sale, &[]).await;
    assert_eq!(closed.0, 200, "{}", closed.1);
    let recorded = "SELECT contact_id FROM customers.closing_owners WHERE deal_id = $1";
    let recorded: Vec<Uuid> = sqlx::query_scalar(recorded)
        .bind(sale)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(recorded, [rui]);
    for uri in [
        format!("/api/deals/{sale}"),
        format!("/api/deals/{sale}/timeline"),
    ] {
        let (status, read) = get_as(&team.router, &team.of_caio, &uri).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        assert!(!read.to_string().contains(&rui.to_string()), "{read}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_closing_and_a_request_of_the_owner_see_each_other(pool: PgPool) {
    let team = Team::new(&pool).await;
    let buyer = complete(&team.router, &team.of_caio, "52998224725").await;
    for is_closed_first in [true, false] {
        let (rui, property) = owned(&team, &team.of_bia).await;
        let sale = sale_of(&team, &team.of_caio, buyer, property).await;
        let close = || {
            let uri = format!("/api/deals/{sale}/close");
            spawn(&team.router, &team.of_caio, "POST", uri, closing(&[]))
        };
        let ask = || {
            let (router, session) = (team.router.clone(), team.of_ana.clone());
            tokio::spawn(async move {
                let fields: [(&str, &[u8]); 2] = [
                    ("reason", b"A pessoa pediu"),
                    ("current_password", PASSWORD.as_bytes()),
                ];
                ask_to_erase(&router, &session, rui, &fields).await
            })
        };
        let calls: [&dyn Fn() -> Call; 2] = match is_closed_first {
            true => [&close, &ask],
            false => [&ask, &close],
        };
        let [first, second] = in_order(&pool, CUSTOMER, rui, calls).await;
        if is_closed_first {
            // The deal was already closed: its 5 years count, and no request opens.
            assert_eq!((first.0, second.0), (200, 200), "{} {}", first.1, second.1);
            assert_eq!(second.1["data"]["id"], Value::Null);
        } else {
            assert_eq!((first.0, second.0), (201, 200), "{} {}", first.1, second.1);
            let request = id_of(&first.1);
            assert!(matches!(asked(&team, request).await[..], [(_, false)]));
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_reopening_waits_for_what_decides_about_an_owner(pool: PgPool) {
    let team = Team::new(&pool).await;
    let app = app_role_pool(&pool).await;
    let buyer = complete(&team.router, &team.of_caio, "52998224725").await;
    let [stage, _] = stages_of(&team.router, &team.of_caio).await;
    for what in ["answer", "routine", "merge"] {
        for is_reopened_first in [true, false] {
            let case = format!("{what}, reopened first: {is_reopened_first}");
            let (rui, property) = owned(&team, &team.of_bia).await;
            let kept = team.customer(&team.of_bia, "Rui de novo").await;
            let sale = sale_of(&team, &team.of_caio, buyer, property).await;
            // With a request open nobody merges them.
            let request = match what {
                "merge" => None,
                _ => Some(ask(&team.router, &team.of_ana, rui).await),
            };
            let closed = close(&team, &team.of_caio, sale, &[]).await;
            assert_eq!(closed.0, 200, "{case} {}", closed.1);
            let yes = match request {
                Some(request) => keeping(&asked(&team, request).await),
                None => Value::Null,
            };
            if let ("routine", Some(request)) = (what, request) {
                let answered = answer(&team.router, &team.of_ana, request, yes.clone()).await;
                assert_eq!(answered.0, 204, "{case} {}", answered.1);
            }

            let reopen = || {
                let uri = format!("/api/deals/{sale}/reopen");
                let body = json!({ "version": 2, "stage_id": stage, "reason": "Voltou atrás" });
                spawn(&team.router, &team.of_caio, "POST", uri, body)
            };
            let other = || match (what, request) {
                ("answer", Some(request)) => {
                    let uri = format!("/api/erasure-requests/{request}/closing-answer");
                    spawn(&team.router, &team.of_ana, "POST", uri, yes.clone())
                }
                ("merge", _) => {
                    let uri = format!("/api/contacts/{kept}/merge");
                    let body = json!({ "version": 1, "other_id": rui, "other_version": 1 });
                    spawn(&team.router, &team.of_bia, "POST", uri, body)
                }
                _ => {
                    let app = app.clone();
                    tokio::spawn(async move {
                        days_later(&app, 40).await;
                        (200, Value::Null)
                    })
                }
            };
            let calls: [&dyn Fn() -> Call; 2] = match is_reopened_first {
                true => [&reopen, &other],
                false => [&other, &reopen],
            };
            let [first, second] = in_order(&pool, CUSTOMER, rui, calls).await;
            assert!([200, 204].contains(&first.0), "{case} {}", first.1);
            match (what, is_reopened_first) {
                ("answer", true) => refused(&second, 409, "refused"),
                ("merge", false) => refused(&second, 409, "conflict"),
                _ => assert_eq!(second.0, 200, "{case} {}", second.1),
            }
            if let Some(request) = request {
                assert_eq!(state(&team, request).await, (false, false), "{case}");
                // Reopened before the routine ran, nothing kept the data any more.
                let is_gone = what == "routine" && is_reopened_first;
                assert_eq!(is_erased(&pool, rui).await, is_gone, "{case}");
            }
        }
    }
}
