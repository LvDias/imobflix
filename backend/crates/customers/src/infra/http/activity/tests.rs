use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, InMemoryStorage, clock};
use sqlx::PgPool;
use time::Duration;
use time::format_description::well_known::Rfc3339;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::audit::contact_anonymized;
use crate::application::ports::Member;
use crate::application::ports::fakes::{InMemoryLimits, InMemoryMemberDirectory};
use crate::application::repositories::traits::{
    AnonymizeResult, Erased, PrivacyRepository, ShownToErase,
};
use crate::application::scope::Scope;
use crate::context::CustomersContext;
use crate::infra::database::PostgresPrivacyRepository;
use crate::test_support::{
    actor, both_past_the_first_reading, broker, encryption, insert_contact, insert_deal,
};

const BROKER: &[&str] = &["customer:read", "customer:write"];
const OWNER: &[&str] = &["customer:read", "customer:write", "customer:manage"];

type HistoryRow = (
    &'static str,
    Option<Uuid>,
    Option<&'static str>,
    Option<i64>,
    Value,
    Value,
);

async fn app(pool: &PgPool, people: &[(&Actor, &str)]) -> Router {
    shared_kernel::migrate(pool).await.unwrap();
    let mut members = InMemoryMemberDirectory::default();
    for (person, name) in people {
        let member = Member {
            id: Uuid::now_v7(),
            user_id: person.user_id(),
            name: name.to_string(),
            is_owner: false,
            is_active: true,
            is_in_agency: false,
            sees_all_customers: true,
        };
        members = members.with(person.workspace_id(), member);
    }
    super::router(&CustomersContext {
        property_directory: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        property_lock: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        managers: Arc::new(crate::infra::database::TheseManagers::default()),
        passwords: Arc::new(crate::application::ports::fakes::FakePasswordCheck),
        properties: crate::test_support::no_properties(),
        site_form_limits: Default::default(),
        departures: Default::default(),
        referrals_enabled: false,
        visits_enabled: false,
        property_visits_enabled: false,
        property_match_enabled: false,
        proposals_enabled: true,
        rent_funnel_enabled: false,
        owner_notice_retention: None,
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(members),
        limits: Arc::new(InMemoryLimits::default()),
        deal_stopped_after_days: 30,
        storage: Arc::new(InMemoryStorage::default()),
    })
}

async fn send(app: &Router, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app
        .clone()
        .layer(Extension(who.clone()))
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn minutes_ago(minutes: i64) -> String {
    (clock::now() - Duration::minutes(minutes))
        .format(&Rfc3339)
        .unwrap()
}

fn list<'a>(body: &'a Value, field: &str) -> Vec<&'a Value> {
    let entries = body["data"].as_array().unwrap();
    entries.iter().map(|entry| &entry[field]).collect()
}

async fn stored(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM customers.activities WHERE kind IN ('call', 'message', 'visit', 'proposal', 'note')) \
         + (SELECT count(*) FROM kernel.outbox)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_timeline_of_a_contact_joins_its_own_entries_and_those_of_its_deals(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let workspace_id = broker.workspace_id();
    let app = app(&pool, &[(&broker, "Rui Inventado")]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let deal = insert_deal(&pool, &[&ana, &bia]).await;
    let other_deal = insert_deal(&pool, &[&bia]).await;
    let when = minutes_ago(5);
    for body in [
        json!({ "contact_id": ana.id(), "kind": "call", "occurred_at": minutes_ago(9) }),
        json!({ "deal_id": deal.id(), "kind": "proposal", "occurred_at": when, "amount_cents": 100, "text": " Aceita?\nTalvez " }),
        json!({ "contact_id": bia.id(), "kind": "visit", "occurred_at": minutes_ago(3) }),
        json!({ "deal_id": other_deal.id(), "kind": "note", "text": "Oi", "occurred_at": minutes_ago(2) }),
    ] {
        let (status, answer) = send(&app, &broker, "POST", "/activities", body).await;
        assert_eq!(status, 201, "{answer}");
    }

    let of_ana = format!("/contacts/{}/timeline", ana.id());
    let (status, body) = send(&app, &broker, "GET", &of_ana, json!({})).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["meta"],
        json!({ "page": 1, "per_page": 20, "total": 3 })
    );
    let entries = body["data"].as_array().unwrap();
    assert_eq!(
        entries[0],
        json!({
            "id": entries[0]["id"],
            "type": "history",
            "author": null,
            "deal": { "id": deal.id(), "property_title": null },
            "occurred_at": entries[0]["occurred_at"],
            "change": { "kind": "deal_created" },
        })
    );
    assert_eq!(
        entries[1],
        json!({
            "id": entries[1]["id"],
            "type": "record",
            "author": "Rui Inventado",
            "deal": { "id": deal.id(), "property_title": null },
            "occurred_at": when,
            "kind": "proposal",
            "text": "Aceita?\nTalvez",
            "amount_cents": 100,
            "can_edit": true,
            "version": 1,
        })
    );
    assert_eq!(entries[2]["kind"], "call");
    assert_eq!(entries[2]["deal"], Value::Null);

    let (_, second) = send(
        &app,
        &broker,
        "GET",
        &format!("{of_ana}?per_page=1&page=2"),
        json!({}),
    )
    .await;
    assert_eq!(second["data"], json!([entries[1]]));
    let of_deal = format!("/deals/{}/timeline", deal.id());
    for (entry_type, kinds) in [("record", json!(["proposal"])), ("history", json!([null]))] {
        let uri = format!("{of_deal}?type={entry_type}");
        let (_, body) = send(&app, &broker, "GET", &uri, json!({})).await;
        assert_eq!(json!(list(&body, "kind")), kinds);
        assert_eq!(body["meta"]["total"], 1);
    }

    sqlx::query("UPDATE customers.deals SET deleted_at = now() WHERE id = $1")
        .bind(deal.id())
        .execute(&pool)
        .await
        .unwrap();
    let (_, body) = send(&app, &broker, "GET", &of_ana, json!({})).await;
    assert_eq!(list(&body, "kind"), ["call"]);
    assert_eq!(send(&app, &broker, "GET", &of_deal, json!({})).await.0, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn every_change_of_a_deal_reads_with_names_and_without_ids(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[(&broker, "Rui Inventado")]).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let rows: Vec<HistoryRow> = vec![
        (
            "stage_changed",
            None,
            None,
            None,
            json!({ "change": { "from": "Novo", "to": "Visita" } }),
            json!({ "from": "Novo", "to": "Visita" }),
        ),
        (
            "value_changed",
            None,
            None,
            None,
            json!({ "values": { "from_cents": null, "to_cents": 5 } }),
            json!({ "from": null, "to": 5 }),
        ),
        (
            "assignee_added",
            None,
            None,
            None,
            json!({ "user": { "user_id": broker.user_id() } }),
            json!({ "name": "Rui Inventado" }),
        ),
        (
            "assignee_removed",
            None,
            None,
            None,
            json!({ "user": { "user_id": Uuid::now_v7() } }),
            json!({ "name": "Pessoa removida" }),
        ),
        (
            "party_added",
            Some(ana.id()),
            None,
            None,
            json!({ "role": { "role": "co_buyer" } }),
            json!({ "name": "Ana Inventada", "role": "co_buyer" }),
        ),
        (
            "party_removed",
            Some(ana.id()),
            None,
            None,
            json!({ "role": { "role": "seller" } }),
            json!({ "name": "Ana Inventada", "role": "seller" }),
        ),
        (
            "party_role_changed",
            Some(ana.id()),
            None,
            None,
            json!({ "change": { "from": "buyer", "to": "seller" } }),
            json!({ "name": "Ana Inventada", "from": "buyer", "to": "seller" }),
        ),
        ("deal_closed", None, None, Some(9), Value::Null, json!({})),
        (
            "deal_lost",
            None,
            Some("Mudou"),
            None,
            json!({ "reason": { "reason": "other" } }),
            json!({ "reason": "other", "text": "Mudou" }),
        ),
        (
            "deal_lost",
            None,
            None,
            None,
            Value::Null,
            json!({ "reason": null, "text": null }),
        ),
        (
            "deal_reopened",
            None,
            Some("Voltou"),
            None,
            Value::Null,
            json!({ "reason": "Voltou" }),
        ),
    ];
    let mut expected = Vec::new();
    for (minute, (kind, contact_id, body, amount, details, change)) in rows.into_iter().enumerate()
    {
        sqlx::query(
            "INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, kind, body, amount_cents, \
             details, occurred_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, NULLIF($8, 'null'::jsonb), \
             now() - make_interval(mins => $9 + 1), now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(broker.workspace_id())
        .bind(contact_id)
        .bind(deal.id())
        .bind(kind)
        .bind(body)
        .bind(amount)
        .bind(details)
        .bind(i32::try_from(minute).unwrap())
        .execute(&pool)
        .await
        .unwrap();
        let mut change = change;
        change["kind"] = json!(kind);
        expected.push(change);
    }
    expected.insert(0, json!({ "kind": "deal_created" }));

    let uri = format!("/deals/{}/timeline", deal.id());
    let (status, body) = send(&app, &broker, "GET", &uri, json!({})).await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(json!(list(&body, "change")), json!(expected));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_action_answers_the_first_record_and_writes_nothing(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let stranger = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[(&broker, "Rui Inventado")]).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let eva = insert_contact(&pool, stranger.workspace_id(), "Eva Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let start = stored(&pool).await;
    let when = minutes_ago(5);
    let body = |action_id: Option<Uuid>, text: &str| {
        json!({
            "action_id": action_id,
            "contact_id": ana.id(),
            "kind": "note",
            "occurred_at": when,
            "text": text,
        })
    };
    let register =
        async |who: &Actor, body: Value| send(&app, who, "POST", "/activities", body).await;
    let code = Some(Uuid::now_v7());

    let first = register(&broker, body(code, "Conversa inventada")).await;
    assert_eq!(first.0, 201, "{}", first.1);
    for text in ["Conversa inventada", " "] {
        assert_eq!(register(&broker, body(code, text)).await, first);
    }
    assert_eq!(stored(&pool).await - start, 2);

    let mut theirs = body(code, "Outra conta");
    theirs["contact_id"] = json!(eva.id());
    let (status, theirs) = register(&stranger, theirs).await;
    assert_eq!(status, 201, "{theirs}");
    assert_eq!(theirs["data"]["contact_id"], json!(eva.id()));
    let on_the_deal = json!({
        "action_id": Uuid::now_v7(), "deal_id": deal.id(), "kind": "call", "occurred_at": when,
    });
    let of_deal = register(&broker, on_the_deal.clone()).await;
    assert_eq!(of_deal.0, 201);
    assert_eq!(register(&broker, on_the_deal).await, of_deal);
    for code in [Some(Uuid::now_v7()), None, None] {
        let sent = register(&broker, body(code, "Conversa inventada")).await;
        assert_eq!(sent.0, 201);
        assert_ne!(sent.1["data"]["id"], first.1["data"]["id"]);
    }
    assert_eq!(stored(&pool).await - start, 12);

    let uri = format!("/activities/{}", first.1["data"]["id"].as_str().unwrap());
    let colleague = actor(broker.workspace_id(), OWNER);
    let not_theirs = register(&colleague, body(code, "Conversa inventada")).await;
    assert_eq!(not_theirs.0, 404);
    let reader = actor(broker.workspace_id(), &["customer:read"]);
    assert_eq!(register(&reader, body(code, "Oi")).await.0, 403);
    let mut invalid = body(None, "Oi");
    invalid["action_id"] = json!("abc");
    let refused = register(&broker, invalid).await;
    assert_eq!(refused.0, 422);
    assert_eq!(refused.1["error"]["field"], "action_id");
    assert_eq!(send(&app, &broker, "DELETE", &uri, json!({})).await.0, 200);
    let before = stored(&pool).await;
    assert_eq!(register(&broker, body(code, "Oi")).await, not_theirs);
    assert_eq!(stored(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_action_is_not_found_by_who_no_longer_sees_the_customer(pool: PgPool) {
    let author = broker(Uuid::now_v7());
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, author.workspace_id(), "Ana Inventada").await;
    let give_to = async |member_id: Option<Uuid>| {
        sqlx::query("UPDATE customers.contacts SET ownership = 'agency', assignee_member_id = $2 WHERE id = $1")
            .bind(ana.id())
            .bind(member_id)
            .execute(&pool)
            .await
            .unwrap();
    };
    let body = json!({
        "action_id": Uuid::now_v7(), "contact_id": ana.id(), "kind": "note",
        "occurred_at": minutes_ago(5), "text": "Conversa inventada",
    });
    give_to(author.agency_member_id()).await;
    let first = send(&app, &author, "POST", "/activities", body.clone()).await;
    assert_eq!(first.0, 201, "{}", first.1);
    let before = stored(&pool).await;

    give_to(Some(Uuid::now_v7())).await;
    let (status, answer) = send(&app, &author, "POST", "/activities", body.clone()).await;
    assert_eq!(status, 404, "{answer}");
    assert!(!answer.to_string().contains("Conversa"));
    assert_eq!(stored(&pool).await, before);

    give_to(author.agency_member_id()).await;
    assert_eq!(
        send(&app, &author, "POST", "/activities", body).await,
        first
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_action_brings_back_no_text_of_an_anonymized_customer(pool: PgPool) {
    let author = actor(Uuid::now_v7(), BROKER);
    let workspace_id = author.workspace_id();
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let [of_contact, of_deal] =
        [("contact_id", ana.id()), ("deal_id", deal.id())].map(|(target, id)| {
            json!({
                "action_id": Uuid::now_v7(), target: id, "kind": "note",
                "occurred_at": minutes_ago(5), "text": "Conversa inventada",
            })
        });
    for body in [&of_contact, &of_deal] {
        let (status, answer) = send(&app, &author, "POST", "/activities", body.clone()).await;
        assert_eq!(status, 201, "{answer}");
    }

    let audit = |erased: &Erased| contact_anonymized(&author, ana.id(), erased);
    let everything = Scope::everything_in(workspace_id);
    let erased = PostgresPrivacyRepository::new(
        pool.clone(),
        encryption(),
        crate::test_support::no_properties(),
    )
    .anonymize(
        everything,
        ana.id(),
        "Ana Inventada",
        &ShownToErase::default(),
        clock::now(),
        &audit,
    )
    .await
    .unwrap();
    assert!(matches!(erased, AnonymizeResult::Anonymized(_)));
    let before = stored(&pool).await;

    let (status, answer) = send(&app, &author, "POST", "/activities", of_contact).await;
    assert_eq!(status, 404, "{answer}");
    let (status, answer) = send(&app, &author, "POST", "/activities", of_deal).await;
    assert_eq!(
        (status, &answer["data"]["text"]),
        (201, &Value::Null),
        "{answer}"
    );
    assert_eq!(stored(&pool).await, before);
    let texts: Vec<Option<String>> =
        sqlx::query_scalar("SELECT body FROM customers.activities WHERE action_id IS NOT NULL")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(texts, [None, None]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_proposal_in_an_agency_holds_the_deal_once(pool: PgPool) {
    let author = actor(Uuid::now_v7(), BROKER).in_agency(Uuid::now_v7());
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, author.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let body = json!({
        "action_id": Uuid::now_v7(), "deal_id": deal.id(), "kind": "proposal",
        "occurred_at": minutes_ago(5), "amount_cents": 100,
    });
    let (one, other) = both_past_the_first_reading(
        &pool,
        send(&app, &author, "POST", "/activities", body.clone()),
        send(&app, &author, "POST", "/activities", body.clone()),
    )
    .await;
    let later = send(&app, &author, "POST", "/activities", body).await;
    assert_eq!(one.0, 201, "{}", one.1);
    assert_eq!([&other, &later], [&one, &one]);

    let facts: Vec<(Uuid, Option<Uuid>, bool)> =
        sqlx::query_as("SELECT deal_id, activity_id, ended_at IS NULL FROM customers.hold_facts")
            .fetch_all(&pool)
            .await
            .unwrap();
    let id: Uuid = one.1["data"]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(facts, [(deal.id(), Some(id), true)]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_counter_offer_in_an_agency_holds_the_deal_for_who_registered_it(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let [author_member, colleague_member] = [Uuid::now_v7(), Uuid::now_v7()];
    let author = actor(workspace_id, BROKER).in_agency(author_member);
    let colleague = actor(workspace_id, BROKER).in_agency(colleague_member);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let first = offered(&app, &author, deal).await;
    let counter = offer(deal, "owner", 110, json!({ "id": first, "version": 1 }));
    let (status, counter) = send(&app, &colleague, "POST", "/activities", counter).await;
    assert_eq!(status, 201, "{counter}");

    let mut facts: Vec<(Uuid, Option<Uuid>, Uuid, bool)> = sqlx::query_as(
        "SELECT deal_id, activity_id, member_id, ended_at IS NULL FROM customers.hold_facts",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let id = |id: &str| Some(id.parse::<Uuid>().unwrap());
    let counter = id(counter["data"]["id"].as_str().unwrap());
    let mut expected = [
        (deal, id(&first), author_member, true),
        (deal, counter, colleague_member, true),
    ];
    facts.sort();
    expected.sort();
    assert_eq!(facts, expected);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_same_action_at_the_same_time_registers_one_record(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[(&broker, "Rui Inventado")]).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let start = stored(&pool).await;
    for round in 1..=5 {
        let body = json!({
            "action_id": Uuid::now_v7(),
            "contact_id": ana.id(),
            "kind": "call",
            "occurred_at": minutes_ago(5),
        });
        let (one, other) = both_past_the_first_reading(
            &pool,
            send(&app, &broker, "POST", "/activities", body.clone()),
            send(&app, &broker, "POST", "/activities", body.clone()),
        )
        .await;
        assert_eq!(one.0, 201, "{}", one.1);
        assert_eq!(one, other);
        assert_eq!(stored(&pool).await - start, 2 * round);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_record_answers_422_on_its_field_and_writes_nothing(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let elsewhere = insert_contact(&pool, Uuid::now_v7(), "Bia Inventada").await;
    let deal_elsewhere = insert_deal(&pool, &[&elsewhere]).await;
    let ahead = minutes_ago(-5);
    for (field, value) in [
        ("contact_id", json!(elsewhere.id())),
        ("contact_id", Value::Null),
        ("contact_id", json!("nope")),
        ("deal_id", json!(deal_elsewhere.id())),
        ("kind", json!("stage_changed")),
        ("occurred_at", json!(ahead)),
        ("occurred_at", json!("0000-01-01T00:00:00+23:00")),
        ("occurred_at", json!("22/12/2026")),
        ("text", json!(" ")),
        ("text", json!("a".repeat(2001))),
        ("amount_cents", json!(1)),
    ] {
        let mut body = json!({
            "contact_id": ana.id(), "kind": "note", "text": "Oi", "occurred_at": minutes_ago(1),
        });
        body[field] = value.clone();
        let (status, answer) = send(&app, &broker, "POST", "/activities", body).await;
        assert_eq!(status, 422, "{field} {value}");
        assert_eq!(answer["error"]["field"], field, "{value}");
    }
    let only_deal = json!({
        "deal_id": deal_elsewhere.id(), "kind": "call", "occurred_at": minutes_ago(1),
    });
    let (status, answer) = send(&app, &broker, "POST", "/activities", only_deal).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("deal_id"))
    );
    assert_eq!(stored(&pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_record_changes_only_by_its_author_or_the_owner_and_history_never(pool: PgPool) {
    let author = actor(Uuid::now_v7(), BROKER);
    let workspace_id = author.workspace_id();
    let [colleague, owner] = [BROKER, OWNER].map(|granted| actor(workspace_id, granted));
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let body = json!({
        "deal_id": deal.id(), "kind": "note", "text": "Texto reservado", "occurred_at": minutes_ago(2),
    });
    let (_, created) = send(&app, &author, "POST", "/activities", body.clone()).await;
    let uri = format!("/activities/{}", created["data"]["id"].as_str().unwrap());
    let changed = json!({ "version": 1, "kind": "call", "occurred_at": minutes_ago(1) });
    let stranger = actor(Uuid::now_v7(), OWNER);

    for (who, status) in [(&colleague, 403), (&stranger, 404)] {
        for method in ["PUT", "DELETE"] {
            let answer = send(&app, who, method, &uri, changed.clone()).await;
            assert_eq!(answer.0, status, "{method}");
        }
    }
    let timeline = format!("/deals/{}/timeline", deal.id());
    let (_, entries) = send(&app, &colleague, "GET", &timeline, json!({})).await;
    assert_eq!(list(&entries, "can_edit"), [&Value::Null, &json!(false)]);
    assert_eq!(entries["data"][1]["text"], "Texto reservado");
    let history = format!("/activities/{}", entries["data"][0]["id"].as_str().unwrap());
    for method in ["PUT", "DELETE"] {
        let answer = send(&app, &owner, method, &history, changed.clone()).await;
        assert_eq!(answer.0, 404, "{method}");
    }

    let (status, saved) = send(&app, &author, "PUT", &uri, changed.clone()).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["kind"], "call");
    assert_eq!(saved["data"]["text"], Value::Null);
    assert_eq!(saved["data"]["deal_id"], json!(deal.id()));
    let (_, entries) = send(&app, &owner, "GET", &timeline, json!({})).await;
    assert_eq!(entries["data"][1]["kind"], "call");
    assert_eq!(entries["data"][1]["can_edit"], true);
    assert_eq!(send(&app, &owner, "DELETE", &uri, json!({})).await.0, 200);
    assert_eq!(send(&app, &owner, "DELETE", &uri, json!({})).await.0, 404);
    let (_, entries) = send(&app, &owner, "GET", &timeline, json!({})).await;
    assert_eq!(entries["meta"]["total"], 1);

    let audit: Vec<(String, String)> = sqlx::query_as(
        "SELECT payload->>'action', payload::text FROM kernel.outbox \
         WHERE payload->>'entity' = 'activity' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<&str> = audit.iter().map(|(action, _)| action.as_str()).collect();
    assert_eq!(actions, ["created", "updated", "deleted"]);
    assert!(audit.iter().all(|(_, text)| !text.contains("reservado")));
}

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_reaches_no_timeline(pool: PgPool) {
    let stranger = actor(Uuid::now_v7(), OWNER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, Uuid::now_v7(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    for uri in [
        format!("/contacts/{}/timeline", ana.id()),
        format!("/deals/{}/timeline", deal.id()),
        "/contacts/nope/timeline".into(),
        "/deals/nope/timeline".into(),
    ] {
        assert_eq!(send(&app, &stranger, "GET", &uri, json!({})).await.0, 404);
    }
}

fn offer(deal: Uuid, made_by: &str, amount_cents: i64, answers: Value) -> Value {
    json!({
        "action_id": Uuid::now_v7(), "deal_id": deal, "kind": "proposal",
        "occurred_at": minutes_ago(5), "amount_cents": amount_cents, "text": "À vista",
        "proposal": { "made_by": made_by, "valid_until": null, "answers": answers },
    })
}

fn answer_with(version: i64, status: &str) -> Value {
    json!({ "action_id": Uuid::now_v7(), "version": version, "status": status })
}

/// The id of a new open proposal.
async fn offered(app: &Router, who: &Actor, deal: Uuid) -> String {
    let body = offer(deal, "buyer", 100, Value::Null);
    let (status, made) = send(app, who, "POST", "/activities", body).await;
    assert_eq!(status, 201, "{made}");
    assert_eq!(made["data"]["proposal"]["status"], "open");
    made["data"]["id"].as_str().unwrap().to_string()
}

async fn states(app: &Router, who: &Actor, deal: Uuid) -> Vec<String> {
    let uri = format!("/deals/{deal}/timeline?type=proposal&per_page=100");
    let (status, listed) = send(app, who, "GET", &uri, json!({})).await;
    assert_eq!(status, 200, "{listed}");
    let mut states: Vec<_> = list(&listed, "proposal")
        .iter()
        .map(|proposal| proposal["status"].as_str().unwrap().to_string())
        .collect();
    states.sort();
    states
}

async fn answers_told(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM customers.activities WHERE kind = 'proposal_answered'")
        .fetch_one(pool)
        .await
        .unwrap()
}

fn code(answer: &(u16, Value)) -> (u16, Option<&str>) {
    (answer.0, answer.1["error"]["code"].as_str())
}

#[sqlx::test(migrations = "./migrations")]
async fn two_answers_at_the_same_time_leave_one_and_a_lost_one_is_repeated(pool: PgPool) {
    let rui = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, rui.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let colleague = actor(rui.workspace_id(), OWNER);
    let answer = async |who: &Actor, id: &str, body: Value| {
        send(&app, who, "POST", &format!("/activities/{id}/answer"), body).await
    };

    let id = offered(&app, &rui, deal).await;
    let (one, other) = both_past_the_first_reading(
        &pool,
        answer(&rui, &id, answer_with(1, "accepted")),
        answer(&colleague, &id, answer_with(1, "refused")),
    )
    .await;
    let mut codes = [code(&one), code(&other)];
    codes.sort();
    assert_eq!(codes, [(200, None), (409, Some("conflict"))]);
    assert_eq!(answers_told(&pool).await, 1);

    let id = offered(&app, &rui, deal).await;
    let lost = answer_with(1, "withdrawn");
    let (one, other) = both_past_the_first_reading(
        &pool,
        answer(&rui, &id, lost.clone()),
        answer(&rui, &id, lost.clone()),
    )
    .await;
    assert_eq!(one.0, 200, "{}", one.1);
    assert_eq!(one, other);
    let before = (stored(&pool).await, answers_told(&pool).await);
    assert_eq!(answer(&rui, &id, lost.clone()).await, one);
    assert_eq!((stored(&pool).await, answers_told(&pool).await), before);
    assert_eq!(answer(&colleague, &id, lost.clone()).await.0, 409);
    let another = offered(&app, &rui, deal).await;
    assert_eq!(answer(&rui, &another, lost).await.0, 404);
    assert!(states(&app, &rui, deal).await.contains(&"open".to_string()));

    let reader = actor(rui.workspace_id(), &["customer:read"]);
    assert_eq!(answer(&reader, &id, answer_with(2, "open")).await.0, 403);
    let stranger = actor(Uuid::now_v7(), OWNER);
    assert_eq!(answer(&stranger, &id, answer_with(2, "open")).await.0, 404);
    let line = json!({ "deal_id": deal, "kind": "proposal", "occurred_at": minutes_ago(5), "amount_cents": 1 });
    let (_, line) = send(&app, &rui, "POST", "/activities", line).await;
    let line = line["data"]["id"].as_str().unwrap();
    assert_eq!(answer(&rui, line, answer_with(1, "accepted")).await.0, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_one_is_accepted_at_a_time_and_an_answer_is_undone(pool: PgPool) {
    let rui = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, rui.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let answer = async |id: &str, version: i64, status: &str| {
        let uri = format!("/activities/{id}/answer");
        send(&app, &rui, "POST", &uri, answer_with(version, status)).await
    };
    let [first, second] = [
        offered(&app, &rui, deal).await,
        offered(&app, &rui, deal).await,
    ];
    let (one, other) = both_past_the_first_reading(
        &pool,
        answer(&first, 1, "accepted"),
        answer(&second, 1, "accepted"),
    )
    .await;
    let mut codes = [code(&one), code(&other)];
    codes.sort();
    assert_eq!(codes, [(200, None), (409, Some("refused"))]);
    assert_eq!(states(&app, &rui, deal).await, ["accepted", "open"]);
    let (accepted, open) = if one.0 == 200 {
        (first, second)
    } else {
        (second, first)
    };

    let uri = format!("/activities/{accepted}");
    let edit = json!({
        "version": 2, "kind": "proposal", "occurred_at": minutes_ago(5), "amount_cents": 7,
    });
    assert_eq!(
        code(&send(&app, &rui, "PUT", &uri, edit).await),
        (409, Some("refused"))
    );
    assert_eq!(
        code(&send(&app, &rui, "DELETE", &uri, json!({})).await),
        (409, Some("refused"))
    );
    assert_eq!(
        code(&answer(&accepted, 2, "refused").await),
        (409, Some("refused"))
    );
    assert_eq!(answer(&accepted, 2, "open").await.0, 200);
    assert_eq!(answer(&open, 1, "accepted").await.0, 200);
    assert_eq!(states(&app, &rui, deal).await, ["accepted", "open"]);
    assert_eq!(send(&app, &rui, "DELETE", &uri, json!({})).await.0, 200);
    assert_eq!(states(&app, &rui, deal).await, ["accepted"]);

    let uri = format!("/deals/{deal}/timeline?type=history");
    let (_, history) = send(&app, &rui, "GET", &uri, json!({})).await;
    let told: Vec<_> = list(&history, "change")
        .into_iter()
        .filter(|change| change["kind"] == "proposal_answered")
        .map(|change| (change["status"].as_str().unwrap(), &change["amount_cents"]))
        .collect();
    let amount = json!(100);
    assert_eq!(
        told,
        [
            ("accepted", &amount),
            ("open", &amount),
            ("accepted", &amount)
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_counter_offer_and_the_answer_it_gives_are_saved_together(pool: PgPool) {
    let rui = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, rui.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let elsewhere = insert_deal(&pool, &[&ana]).await.id();
    let first = offered(&app, &rui, deal).await;
    let post = async |uri: &str, body: Value| send(&app, &rui, "POST", uri, body).await;
    let answers = |version: i64| json!({ "id": first, "version": version });
    let start = stored(&pool).await;

    for refused in [
        offer(deal, "buyer", 90, answers(1)),
        offer(elsewhere, "owner", 90, answers(1)),
        offer(
            deal,
            "owner",
            90,
            json!({ "id": Uuid::now_v7(), "version": 1 }),
        ),
    ] {
        let (status, answer) = post("/activities", refused).await;
        assert_eq!(
            (status, &answer["error"]["field"]),
            (422, &json!("proposal"))
        );
    }
    assert_eq!(
        code(&post("/activities", offer(deal, "owner", 90, answers(7))).await),
        (409, Some("conflict"))
    );
    assert_eq!(stored(&pool).await, start);

    let lost = offer(deal, "owner", 90, answers(1));
    let (one, other) = both_past_the_first_reading(
        &pool,
        post("/activities", lost.clone()),
        post("/activities", lost.clone()),
    )
    .await;
    assert_eq!(one.0, 201, "{}", one.1);
    assert_eq!(one, other);
    assert_eq!(post("/activities", lost).await, one);
    assert_eq!(one.1["data"]["proposal"]["answers_id"], json!(first));
    assert_eq!(states(&app, &rui, deal).await, ["countered", "open"]);
    assert_eq!(
        code(&post("/activities", offer(deal, "owner", 80, answers(2))).await),
        (409, Some("refused"))
    );

    let undo = format!("/activities/{first}/answer");
    assert_eq!(
        code(&post(&undo, answer_with(2, "open")).await),
        (409, Some("refused"))
    );
    assert_eq!(states(&app, &rui, deal).await, ["countered", "open"]);
    let counter = format!("/activities/{}", one.1["data"]["id"].as_str().unwrap());
    assert_eq!(send(&app, &rui, "DELETE", &counter, json!({})).await.0, 200);
    assert_eq!(post(&undo, answer_with(2, "open")).await.0, 200);
    assert_eq!(states(&app, &rui, deal).await, ["open"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_accepted_proposal_is_in_the_first_page_even_when_it_is_the_oldest(pool: PgPool) {
    let rui = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, rui.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let mut ids = Vec::new();
    for minutes in [40, 30, 20] {
        let mut body = offer(deal, "buyer", 100, Value::Null);
        body["occurred_at"] = json!(minutes_ago(minutes));
        let (status, made) = send(&app, &rui, "POST", "/activities", body).await;
        assert_eq!(status, 201, "{made}");
        ids.push(made["data"]["id"].clone());
    }
    let page = async |page: u8| {
        let uri = format!("/deals/{deal}/timeline?type=proposal&per_page=1&page={page}");
        let (status, listed) = send(&app, &rui, "GET", &uri, json!({})).await;
        assert_eq!(status, 200, "{listed}");
        listed["data"][0]["id"].clone()
    };
    assert_eq!(
        [page(1).await, page(2).await],
        [ids[2].clone(), ids[1].clone()]
    );
    let uri = format!("/activities/{}/answer", ids[0].as_str().unwrap());
    let accepted = send(&app, &rui, "POST", &uri, answer_with(1, "accepted")).await;
    assert_eq!(accepted.0, 200, "{}", accepted.1);
    assert_eq!(
        [page(1).await, page(2).await, page(3).await],
        [ids[0].clone(), ids[2].clone(), ids[1].clone()]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_fast_clock_stops_no_proposal_and_still_stops_a_line(pool: PgPool) {
    let rui = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, rui.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let post = async |mut body: Value| {
        body["occurred_at"] = json!(minutes_ago(-5));
        send(&app, &rui, "POST", "/activities", body).await
    };

    let (status, first) = post(offer(deal, "buyer", 100, Value::Null)).await;
    assert_eq!(status, 201, "{first}");
    let answers = json!({ "id": first["data"]["id"], "version": 1 });
    let (status, counter) = post(offer(deal, "owner", 110, answers)).await;
    assert_eq!(status, 201, "{counter}");
    let is_past: bool =
        sqlx::query_scalar("SELECT bool_and(occurred_at <= now()) FROM customers.activities")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(is_past);
    let line = json!({ "deal_id": deal, "kind": "proposal", "amount_cents": 1 });
    let (status, refused) = post(line).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("occurred_at"))
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_proposal_past_its_deadline_is_expired_and_still_changed_and_answered(pool: PgPool) {
    let rui = actor(Uuid::now_v7(), BROKER);
    let app = app(&pool, &[]).await;
    let ana = insert_contact(&pool, rui.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await.id();
    let long_ago = "2026-01-10T12:00:00Z";
    let mut body = offer(deal, "buyer", 100, Value::Null);
    body["occurred_at"] = json!(long_ago);
    body["proposal"]["valid_until"] = json!("2026-01-09");
    let (status, refused) = send(&app, &rui, "POST", "/activities", body.clone()).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("valid_until"))
    );
    body["proposal"]["valid_until"] = json!("2026-01-10");
    let (status, made) = send(&app, &rui, "POST", "/activities", body).await;
    assert_eq!(status, 201, "{made}");
    assert_eq!(made["data"]["proposal"]["status"], "expired");
    let uri = format!("/activities/{}", made["data"]["id"].as_str().unwrap());

    let edit = |version: i64, kind: &str, proposal: Value| {
        json!({
            "version": version, "kind": kind, "occurred_at": long_ago, "amount_cents": 100,
            "text": "À vista", "proposal": proposal,
        })
    };
    let put = async |body: Value| send(&app, &rui, "PUT", &uri, body).await;
    assert_eq!(
        code(&put(edit(1, "note", Value::Null)).await),
        (409, Some("refused"))
    );
    let (_, kept) = put(edit(1, "proposal", Value::Null)).await;
    assert_eq!(kept["data"]["proposal"]["valid_until"], "2026-01-10");
    let (_, longer) = put(edit(1, "proposal", json!({ "valid_until": "2099-01-10" }))).await;
    assert_eq!(longer["data"]["proposal"]["status"], "open");
    let (_, passed) = put(edit(2, "proposal", json!({ "valid_until": "2026-01-10" }))).await;
    assert_eq!(passed["data"]["proposal"]["status"], "expired");
    let answer = format!("{uri}/answer");
    let (status, accepted) = send(&app, &rui, "POST", &answer, answer_with(3, "accepted")).await;
    assert_eq!(status, 200, "{accepted}");
    assert_eq!(accepted["data"]["proposal"]["status"], "accepted");
}
