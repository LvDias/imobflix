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
