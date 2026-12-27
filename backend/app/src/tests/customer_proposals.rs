use super::customer_ownership::{agency, member_of, register};
use super::properties::configured;
use super::*;

fn with_proposals(app: &PgPool, proposals_enabled: bool) -> Router {
    let config = AuthConfig {
        proposals_enabled,
        ..auth_config()
    };
    configured(app, config)
}

fn offer(deal: &str) -> Value {
    json!({
        "deal_id": deal, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z",
        "text": "Condição reservada", "amount_cents": 40_000_000,
        "proposal": { "made_by": "buyer", "valid_until": "2099-01-10" },
    })
}

fn answer(version: i64, status: &str) -> Value {
    json!({ "action_id": Uuid::now_v7(), "version": version, "status": status })
}

async fn deal_of(router: &Router, session: &str, contact: Uuid) -> String {
    let body = json!({ "contact_id": contact, "value_cents": 45_000_000 });
    let (status, made) = call(router, session, "POST", "/api/deals", body).await;
    assert_eq!(status, 201, "{made}");
    made["data"]["id"].as_str().unwrap().to_string()
}

#[sqlx::test(migrations = false)]
async fn a_proposal_stays_through_a_merge_and_loses_its_words_with_the_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_proposals(&app, true);
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let api =
        async |method: &str, uri: &str, body| call(&router, &session, method, uri, body).await;
    let (_, me) = api("GET", "/api/me", json!({})).await;
    assert_eq!(me["data"]["proposals_enabled"], true);
    let kept = register(&router, &session, "Eva Inventada", None).await;
    let other = register(&router, &session, "Eva Repetida", None).await;
    let deal = deal_of(&router, &session, other).await;
    let (status, made) = api("POST", "/api/activities", offer(&deal)).await;
    assert_eq!(status, 201, "{made}");
    let uri = format!(
        "/api/activities/{}/answer",
        made["data"]["id"].as_str().unwrap()
    );
    let (status, accepted) = api("POST", &uri, answer(1, "accepted")).await;
    assert_eq!(status, 200, "{accepted}");
    let expected = json!({
        "made_by": "buyer", "valid_until": "2099-01-10", "status": "accepted", "answers_id": null,
    });
    let listed = async || {
        let list = format!("/api/deals/{deal}/timeline?type=proposal");
        let (status, listed) = api("GET", &list, json!({})).await;
        assert_eq!(status, 200, "{listed}");
        listed["data"][0]["proposal"].clone()
    };
    let (_, shown) = api("GET", &format!("/api/deals/{deal}"), json!({})).await;
    assert_eq!(shown["data"]["value_cents"], 45_000_000);

    let merge = format!("/api/contacts/{kept}/merge");
    let body = json!({ "version": 1, "other_id": other, "other_version": 1 });
    let (status, merged) = api("POST", &merge, body).await;
    assert_eq!(status, 200, "{merged}");
    assert_eq!(listed().await, expected);

    let exports = format!("/api/contacts/{kept}/exports");
    let (_, export) = api("POST", &exports, json!({})).await;
    let activities = export["data"]["activities"].as_array().unwrap();
    let exported = activities.iter().find(|one| one["kind"] == "proposal");
    let exported = exported.unwrap_or_else(|| panic!("{export}"));
    assert_eq!(exported["proposal"], expected);
    assert_eq!(exported["text"], "Condição reservada");

    let anonymize = format!("/api/contacts/{kept}/anonymize");
    let name = json!({ "name": "Eva Inventada" });
    assert_eq!(api("POST", &anonymize, name).await.0, 204);
    let version: i64 =
        sqlx::query_scalar("SELECT version FROM customers.activities WHERE kind = 'proposal'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, refused) = api("POST", &uri, answer(version, "open")).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"]["code"], "refused");
    dispatch_all(&pool).await;
    let left: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(t::text, ' ') FROM customers.activities t) \
         || (SELECT string_agg(payload::text, ' ') FROM kernel.outbox) \
         || (SELECT string_agg(changes::text, ' ') FROM audit.records)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!left.contains("reservada"), "{left}");
    assert!(left.contains("40000000"), "{left}");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn who_sees_only_the_deal_answers_and_nobody_outside_it_does(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_proposals(&app, true);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let contact = register(&router, &of_bia, "Eva Inventada", Some("me")).await;
    let deal = deal_of(&router, &of_bia, contact).await;
    let (status, made) = call(&router, &of_bia, "POST", "/api/activities", offer(&deal)).await;
    assert_eq!(status, 201, "{made}");
    let own = format!("/api/activities/{}", made["data"]["id"].as_str().unwrap());
    let uri = format!("{own}/answer");
    let list = format!("/api/deals/{deal}/timeline?type=proposal");

    let (email, phone) = ("dora@example.com", "+5562900000009");
    let outsider = Person::insert(&pool, email, phone, "11144477735", "owner").await;
    let of_outsider = outsider.sign_in(&router).await;
    for session in [&of_caio, &of_outsider] {
        assert_eq!(get_as(&router, session, &list).await.0, 404);
        for (uri, body) in [
            (uri.as_str(), answer(1, "accepted")),
            ("/api/activities", offer(&deal)),
        ] {
            let status = call(&router, session, "POST", uri, body).await.0;
            assert!([404, 422].contains(&status), "{uri} {status}");
        }
    }

    let uri_of_deal = format!("/api/deals/{deal}");
    let (_, read) = get_as(&router, &of_ana, &uri_of_deal).await;
    let change = json!({
        "version": read["data"]["version"],
        "assignee_ids": [member_of(&pool, &bia).await, member_of(&pool, &caio).await],
    });
    let (status, changed) = call(&router, &of_ana, "PATCH", &uri_of_deal, change).await;
    assert_eq!(status, 200, "{changed}");
    let hidden = format!("/api/contacts/{contact}");
    assert_eq!(get_as(&router, &of_caio, &hidden).await.0, 404);
    let (status, listed) = get_as(&router, &of_caio, &list).await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["can_edit"], false);
    let (status, refused) = call(&router, &of_caio, "DELETE", &own, json!({})).await;
    assert_eq!(status, 403, "{refused}");
    let (status, answered) = call(&router, &of_caio, "POST", &uri, answer(1, "refused")).await;
    assert_eq!(status, 200, "{answered}");
    assert_eq!(answered["data"]["proposal"]["status"], "refused");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_proposal_already_saved_is_a_plain_line_while_they_are_off(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let [on, off] = [true, false].map(|is_on| with_proposals(&app, is_on));
    let session = Person::ana(&pool).await.sign_in(&on).await;
    let contact = register(&on, &session, "Eva Inventada", None).await;
    let deal = deal_of(&on, &session, contact).await;
    let mut uris = Vec::new();
    for status in ["accepted", "open"] {
        let (_, made) = call(&on, &session, "POST", "/api/activities", offer(&deal)).await;
        let uri = format!("/api/activities/{}", made["data"]["id"].as_str().unwrap());
        if status == "accepted" {
            let answer_to = format!("{uri}/answer");
            let (code, answered) = call(&on, &session, "POST", &answer_to, answer(1, status)).await;
            assert_eq!(code, 200, "{answered}");
        }
        uris.push(uri);
    }

    let (_, me) = get_as(&off, &session, "/api/me").await;
    assert_eq!(me["data"].get("proposals_enabled"), None);
    let timeline = format!("/api/deals/{deal}/timeline");
    let (_, shown) = get_as(&off, &session, &timeline).await;
    let entries = shown["data"].as_array().unwrap();
    let lines: Vec<&Value> = entries.iter().filter(|e| e["kind"] == "proposal").collect();
    assert_eq!(lines.len(), 2, "{shown}");
    for line in lines {
        assert_eq!(line["amount_cents"], 40_000_000);
        assert_eq!(line["text"], "Condição reservada");
        assert_eq!(line.get("proposal"), None);
    }
    let answered = entries
        .iter()
        .any(|e| e["change"]["kind"] == "proposal_answered");
    assert!(answered, "{shown}");
    let (status, refused) = get_as(&off, &session, &format!("{timeline}?type=proposal")).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["field"], "type");
    for (uri, body, field) in [
        ("/api/activities".to_string(), offer(&deal), "proposal"),
        (
            format!("{}/answer", uris[1]),
            answer(1, "accepted"),
            "status",
        ),
    ] {
        let (status, refused) = call(&off, &session, "POST", &uri, body).await;
        assert_eq!(status, 422, "{refused}");
        assert_eq!(refused["error"]["field"], field);
    }

    // The locks still hold, and the deadline survives an edit that does not know about it.
    let edit = |version: i64| {
        json!({
            "version": version, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z",
            "text": "Outra condição", "amount_cents": 41_000_000,
        })
    };
    let (status, refused) = call(&off, &session, "PUT", &uris[0], edit(2)).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(
        call(&off, &session, "DELETE", &uris[0], json!({})).await.0,
        409
    );
    let (status, edited) = call(&off, &session, "PUT", &uris[1], edit(1)).await;
    assert_eq!(status, 200, "{edited}");
    assert_eq!(edited["data"].get("proposal"), None);
    let (_, back) = get_as(&on, &session, &format!("{timeline}?type=proposal")).await;
    let proposals = back["data"].as_array().unwrap().iter();
    let mut states: Vec<_> = proposals
        .map(|e| {
            (
                e["proposal"]["status"].as_str(),
                &e["proposal"]["valid_until"],
            )
        })
        .collect();
    states.sort_by_key(|(status, _)| *status);
    let day = json!("2099-01-10");
    assert_eq!(states, [(Some("accepted"), &day), (Some("open"), &day)]);
    app.close().await;
}
