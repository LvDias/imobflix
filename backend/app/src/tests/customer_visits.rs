use super::agency_property_people::Team;
use super::customer_ownership::erasure_requests::property_of;
use super::customer_ownership::{agency, member_of, register};
use super::properties::{body, configured};
use super::*;

fn with_visits(app: &PgPool, visits_enabled: bool) -> Router {
    let config = AuthConfig {
        visits_enabled,
        ..auth_config()
    };
    configured(app, config)
}

fn visit(member: Uuid, contact: Uuid, property_id: Option<&str>) -> Value {
    json!({
        "action": "Visita: Casa reservada", "due_on": "2027-01-10", "due_time": "10:00",
        "assignee_id": member, "contact_id": contact,
        "visit": { "property_id": property_id, "note": "Nota reservada" },
    })
}

#[sqlx::test(migrations = false)]
async fn a_visit_outlives_its_property_and_goes_with_the_data_of_the_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_visits(&app, true);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let api = async |method: &str, uri: &str, body: Value| {
        call(&router, &session, method, uri, body).await
    };
    let (_, me) = api("GET", "/api/me", json!({})).await;
    assert_eq!(me["data"]["visits_enabled"], true);
    let contact = register(&router, &session, "Eva Inventada", None).await;
    let (status, property) = api("POST", "/api/properties", body()).await;
    assert_eq!(status, 201, "{property}");
    let property_id = property["data"]["id"].as_str().unwrap();
    let me = member_of(&pool, &ana).await;
    let asked = visit(me, contact, Some(property_id));
    let (status, made) = api("POST", "/api/follow-ups", asked).await;
    assert_eq!(status, 201, "{made}");
    assert_eq!(
        made["data"]["visit"]["property_code"],
        property["data"]["code"]
    );

    let uri = format!(
        "/api/properties/{property_id}?version={}",
        property["data"]["version"]
    );
    let (status, answer) = api("DELETE", &uri, json!({})).await;
    assert!((200..300).contains(&status), "{status} {answer}");
    let (_, listed) = api("GET", "/api/follow-ups", json!({})).await;
    assert_eq!(listed["data"][0]["action"], "Visita: Casa reservada");
    let expected =
        json!({ "property_id": property_id, "property_code": null, "note": "Nota reservada" });
    assert_eq!(listed["data"][0]["visit"], expected);

    let exports = format!("/api/contacts/{contact}/exports");
    let (_, export) = api("POST", &exports, json!({})).await;
    let exported = &export["data"]["follow_ups"][0];
    assert_eq!(exported["is_visit"], true, "{export}");
    assert_eq!(exported["note"], "Nota reservada");

    let anonymize = format!("/api/contacts/{contact}/anonymize");
    let name = json!({ "name": "Eva Inventada" });
    assert_eq!(api("POST", &anonymize, name).await.0, 204);
    dispatch_all(&pool).await;
    let left: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(t::text, ' ') FROM customers.follow_ups t) \
         || (SELECT string_agg(payload::text, ' ') FROM kernel.outbox) \
         || (SELECT string_agg(changes::text, ' ') FROM audit.records)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!left.contains("reservada"), "{left}");
    let kept: Option<Uuid> = sqlx::query_scalar("SELECT property_id FROM customers.follow_ups")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept.map(|id| id.to_string()).as_deref(), Some(property_id));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_visit_is_only_of_who_sees_the_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_visits(&app, true);
    let (_, [_, bia, caio]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let contact = register(&router, &of_bia, "Eva Inventada", Some("me")).await;
    let made = visit(member_of(&pool, &bia).await, contact, None);
    let (status, answer) = call(&router, &of_bia, "POST", "/api/follow-ups", made.clone()).await;
    assert_eq!(status, 201, "{answer}");
    let uri = format!("/api/follow-ups/{}", answer["data"]["id"].as_str().unwrap());

    let (email, phone) = ("dora@example.com", "+5562900000009");
    let outsider = Person::insert(&pool, email, phone, "11144477735", "owner").await;
    for person in [&caio, &outsider] {
        let session = person.sign_in(&router).await;
        let (_, listed) = get_as(&router, &session, "/api/follow-ups").await;
        assert_eq!(listed["meta"]["total"], 0);
        let own = visit(member_of(&pool, person).await, contact, None);
        let (status, refused) = call(&router, &session, "POST", "/api/follow-ups", own).await;
        assert_eq!(status, 422, "{refused}");
        assert_eq!(refused["error"]["field"], "contact_id");
        let result = json!({ "visit_outcome": "happened" });
        for (method, uri, body) in [
            ("PUT", uri.clone(), made.clone()),
            ("POST", format!("{uri}/complete"), result),
            ("DELETE", uri.clone(), json!({})),
        ] {
            let status = call(&router, &session, method, &uri, body).await.0;
            assert_eq!(status, 404, "{method} {uri}");
        }
    }
    let (_, listed) = get_as(&router, &of_bia, "/api/follow-ups").await;
    assert_eq!(listed["data"][0]["visit"]["note"], "Nota reservada");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn nothing_of_the_visits_is_there_while_they_are_off(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let off = with_visits(&app, false);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&off).await;
    let (_, me) = get_as(&off, &session, "/api/me").await;
    assert_eq!(me["data"].get("visits_enabled"), None);
    let contact = register(&off, &session, "Eva Inventada", None).await;
    let asked = visit(member_of(&pool, &ana).await, contact, None);
    let (status, refused) = call(&off, &session, "POST", "/api/follow-ups", asked).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["field"], "visit");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_visit_names_what_the_broker_sees_in_the_overview_and_nothing_else(pool: PgPool) {
    let config = AuthConfig {
        agency_properties_enabled: true,
        visits_enabled: true,
        ..auth_config()
    };
    let team = Team {
        router: configured(&app_role_pool(&pool).await, config),
        ..Team::new(&pool).await
    };
    let overviewed = team.property("agency", team.bia_id, &[]).await;
    let hidden = team.property("captor", team.bia_id, &[]).await;
    let foreign = property_of(&pool, Uuid::now_v7(), &[]).await;
    let caio = &team.of_caio;
    let contact = team.customer(caio, "Eva Inventada").await;
    let schedule = async |property: Uuid| {
        let asked = visit(team.caio_id, contact, Some(&property.to_string()));
        team.call(caio, "POST", "/api/follow-ups", asked).await
    };
    for id in [hidden, foreign] {
        let (status, refused) = schedule(id).await;
        assert_eq!(
            (status, &refused["error"]["field"]),
            (422, &json!("property_id"))
        );
    }
    let (status, made) = schedule(overviewed).await;
    assert_eq!(status, 201, "{made}");
    let shown = async || {
        let (_, listed) = team.call(caio, "GET", "/api/follow-ups", json!({})).await;
        listed["data"][0]["visit"]["property_code"].clone()
    };
    let code = &made["data"]["visit"]["property_code"];
    assert!(code.is_string(), "{made}");
    assert_eq!(shown().await, *code);
    for id in [hidden, foreign] {
        sqlx::query("UPDATE customers.follow_ups SET property_id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(shown().await, Value::Null);
    }
}

async fn visits_of(team: &Team, session: &str, property: Uuid, state: &str) -> Value {
    let uri = format!("/api/properties/{property}/visits?state={state}");
    let (status, answer) = team.call(session, "GET", &uri, json!({})).await;
    assert_eq!(status, 200, "{answer}");
    answer
}

/// How many visits happened, of how many customers.
async fn happened(team: &Team, session: &str, property: Uuid) -> [Value; 2] {
    let answer = visits_of(team, session, property, "happened").await;
    let rows = answer["data"].as_array().unwrap().len();
    assert_eq!(answer["meta"]["total"], rows, "{answer}");
    [answer["meta"]["total"].clone(), answer["customers"].clone()]
}

/// A past visit, with its result: none leaves it open, and null completes it without saying what happened.
async fn past_visit(
    team: &Team,
    (session, member): (&str, Uuid),
    contact: Uuid,
    property: Uuid,
    outcome: Option<Value>,
) -> String {
    let mut asked = visit(member, contact, Some(&property.to_string()));
    asked["due_on"] = json!("2026-01-10");
    let (status, made) = team.call(session, "POST", "/api/follow-ups", asked).await;
    assert_eq!(status, 201, "{made}");
    let id = made["data"]["id"].as_str().unwrap().to_owned();
    if let Some(outcome) = outcome {
        let uri = format!("/api/follow-ups/{id}/complete");
        let body = json!({ "visit_outcome": outcome });
        let (status, answer) = team.call(session, "POST", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    }
    id
}

#[sqlx::test(migrations = false)]
async fn the_page_of_a_property_counts_only_the_visits_that_the_reader_sees(pool: PgPool) {
    let team = Team::new(&pool).await;
    let property = team.property("agency", team.bia_id, &[]).await;
    let (bia, caio) = ((&*team.of_bia, team.bia_id), (&*team.of_caio, team.caio_id));
    let eva = team.customer(caio.0, "Eva Inventada").await;
    let rui = team.customer(caio.0, "Rui Inventado").await;
    let hidden = team.customer(bia.0, "Lia Reservada").await;
    let took_place = || Some(json!("happened"));
    let first = past_visit(&team, caio, eva, property, took_place()).await;
    past_visit(&team, caio, eva, property, took_place()).await;
    for outcome in [json!("missed"), json!("cancelled"), Value::Null] {
        past_visit(&team, caio, rui, property, Some(outcome)).await;
    }
    let open = past_visit(&team, caio, rui, property, None).await;
    past_visit(&team, bia, hidden, property, took_place()).await;

    assert_eq!(happened(&team, caio.0, property).await, [2, 1]);
    assert_eq!(happened(&team, bia.0, property).await, [1, 1]);
    assert_eq!(happened(&team, &team.of_ana, property).await, [3, 2]);
    let scheduled = visits_of(&team, caio.0, property, "scheduled").await;
    assert_eq!(scheduled["meta"]["total"], 1);
    assert_eq!(scheduled["data"][0]["id"], open);
    assert_eq!(scheduled["data"][0]["contact"]["name"], "Rui Inventado");

    // Nothing tells one that only others visited from one that nobody did.
    let [of_others, of_nobody] = [
        team.property("agency", team.bia_id, &[]).await,
        team.property("agency", team.bia_id, &[]).await,
    ];
    past_visit(&team, bia, hidden, of_others, took_place()).await;
    past_visit(&team, bia, hidden, of_others, None).await;
    for state in ["scheduled", "happened"] {
        let nothing = visits_of(&team, caio.0, of_nobody, state).await;
        assert_eq!(nothing["customers"], 0);
        assert_eq!(visits_of(&team, caio.0, of_others, state).await, nothing);
    }

    let removed = sqlx::query(
        "UPDATE customers.activities SET deleted_at = now() \
         WHERE id = (SELECT result_id FROM customers.follow_ups WHERE id = $1::uuid)",
    )
    .bind(first)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(removed.rows_affected(), 1);
    assert_eq!(happened(&team, caio.0, property).await, [1, 1]);
}

#[sqlx::test(migrations = false)]
async fn the_visits_of_a_property_that_is_not_seen_do_not_exist(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let seen = team.property("agency", team.bia_id, &[]).await;
    let (_, me) = team.call(caio, "GET", "/api/me", json!({})).await;
    assert_eq!(me["data"]["property_visits_enabled"], true);
    assert_eq!(happened(&team, caio, seen).await, [0, 0]);

    let removed = team.property("agency", team.bia_id, &[]).await;
    let removal = "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = $2 WHERE id = $1";
    let removal = sqlx::query(removal).bind(removed).bind(team.bia_id);
    removal.execute(&pool).await.unwrap();
    let mut answers = Vec::new();
    for id in [
        Uuid::now_v7(),
        removed,
        team.property("captor", team.bia_id, &[]).await,
        property_of(&pool, Uuid::now_v7(), &[]).await,
    ] {
        let uri = format!("/api/properties/{id}/visits");
        answers.push(team.call(caio, "GET", &uri, json!({})).await);
    }
    assert_eq!(answers[0].0, 404, "{}", answers[0].1);
    assert!(answers.iter().all(|answer| *answer == answers[0]));

    let app = app_role_pool(&pool).await;
    for (visits_enabled, property_visits_enabled) in [(true, false), (false, true)] {
        let config = AuthConfig {
            agency_properties_enabled: true,
            visits_enabled,
            property_visits_enabled,
            ..auth_config()
        };
        let off = configured(&app, config);
        let (_, me) = get_as(&off, caio, "/api/me").await;
        assert_eq!(me["data"].get("property_visits_enabled"), None);
        let uri = format!("/api/properties/{seen}/visits");
        assert_eq!(get_as(&off, caio, &uri).await.0, 404);
    }
}

#[sqlx::test(migrations = false)]
async fn a_past_visit_of_an_erased_customer_says_that_the_record_is_gone(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_visits(&app, true);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let api = async |method: &str, uri: &str, body: Value| {
        let (status, answer) = call(&router, &session, method, uri, body).await;
        assert!((200..300).contains(&status), "{method} {uri} {answer}");
        answer["data"].clone()
    };
    let contact = register(&router, &session, "Eva Inventada", None).await;
    let property = api("POST", "/api/properties", body()).await;
    let property_id = property["id"].as_str().unwrap();
    let deal = json!({ "contact_id": contact, "value_cents": 45_000_000 });
    let deal = api("POST", "/api/deals", deal).await;
    let mut asked = visit(member_of(&pool, &ana).await, contact, Some(property_id));
    asked["deal_id"] = deal["id"].clone();
    asked["due_on"] = json!("2026-01-10");
    let made = api("POST", "/api/follow-ups", asked).await;
    let complete = format!("/api/follow-ups/{}/complete", made["id"].as_str().unwrap());
    api("POST", &complete, json!({ "visit_outcome": "happened" })).await;

    let uri = format!("/api/properties/{property_id}/visits?state=happened");
    let shown = api("GET", &uri, Value::Null).await[0]["contact"].clone();
    assert_eq!(shown["name"], "Eva Inventada");
    assert_eq!(shown.get("is_removed"), None);

    let erased = "UPDATE customers.contacts SET name = 'Pessoa removida', deleted_at = now(), \
                  anonymized_at = now() WHERE id = $1";
    let erased = sqlx::query(erased).bind(contact).execute(&pool).await;
    assert_eq!(erased.unwrap().rows_affected(), 1);
    let shown = api("GET", &uri, Value::Null).await[0]["contact"].clone();
    assert_eq!(shown["name"], "Pessoa removida");
    assert_eq!(shown["is_removed"], true);
    app.close().await;
}
