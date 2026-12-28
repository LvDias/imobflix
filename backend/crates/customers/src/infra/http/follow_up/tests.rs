use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, AuditAction, InMemoryStorage, PageRequest, UseCaseError, clock};
use sqlx::PgPool;
use time::macros::{date, datetime, time};
use time::{Date, Time};
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::audit::follow_up_event;
use crate::application::ports::Member;
use crate::application::ports::RegisteredProperty;
use crate::application::ports::fakes::{
    InMemoryLimits, InMemoryMemberDirectory, InMemoryPropertyDirectory,
};
use crate::application::repositories::traits::{FollowUpFilter, FollowUpRepository, FollowUpWhen};
use crate::application::scope::Scope;
use crate::context::CustomersContext;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, ActivityTarget, FollowUp, FollowUpData,
};
use crate::enterprise::value_objects::RecordKind;
use crate::infra::database::PostgresFollowUpRepository;
use crate::test_support::{
    actor, both_past_the_first_reading, encryption, insert_contact, insert_deal,
    registered_property,
};

const BROKER: &[&str] = &["customer:read", "customer:write"];
const OWNER: &[&str] = &["customer:read", "customer:write", "customer:manage"];

fn member(user_id: Uuid, name: &str, is_active: bool) -> Member {
    Member {
        id: Uuid::now_v7(),
        user_id,
        name: name.into(),
        is_owner: false,
        is_active,
        is_in_agency: false,
        sees_all_customers: true,
    }
}

async fn app(pool: &PgPool, members: &[(Uuid, &Member)]) -> Router {
    app_with(pool, members, InMemoryPropertyDirectory::default(), false).await
}

async fn app_with(
    pool: &PgPool,
    members: &[(Uuid, &Member)],
    properties: InMemoryPropertyDirectory,
    visits_enabled: bool,
) -> Router {
    shared_kernel::migrate(pool).await.unwrap();
    let directory = members.iter().fold(
        InMemoryMemberDirectory::default(),
        |directory, (workspace_id, member)| directory.with(*workspace_id, (*member).clone()),
    );
    let context = CustomersContext {
        property_directory: Arc::new(properties),
        property_lock: Arc::new(InMemoryPropertyDirectory::default()),
        managers: Arc::new(crate::infra::database::TheseManagers::default()),
        passwords: Arc::new(crate::application::ports::fakes::FakePasswordCheck),
        properties: crate::test_support::no_properties(),
        site_form_limits: Default::default(),
        departures: Default::default(),
        referrals_enabled: false,
        visits_enabled,
        property_visits_enabled: false,
        property_match_enabled: false,
        proposals_enabled: false,
        rent_funnel_enabled: false,
        owner_notice_retention: None,
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(directory),
        limits: Arc::new(InMemoryLimits::default()),
        deal_stopped_after_days: 30,
        storage: Arc::new(InMemoryStorage::default()),
    };
    super::router(&context).merge(crate::infra::http::activity::router(&context))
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

async fn insert(
    pool: &PgPool,
    workspace_id: Uuid,
    contact_id: Uuid,
    assignee_id: Uuid,
    due: (Date, Option<Time>),
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, assignee_id, action, due_on, due_time, \
         created_at, updated_at) VALUES ($1, $2, $3, $4, 'Ligar', $5, $6, now(), now())",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(contact_id)
    .bind(assignee_id)
    .bind(due.0)
    .bind(due.1)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrations = "./migrations")]
async fn a_follow_up_is_created_changed_and_completed_once(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app(&pool, &[(workspace_id, &me)]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let mut body = json!({
        "action": " Texto reservado ",
        "due_on": "2026-12-30",
        "due_time": "14:05",
        "assignee_id": me.id,
        "contact_id": ana.id(),
        "deal_id": deal.id(),
    });

    let (status, created) = send(&app, &broker, "POST", "/follow-ups", body.clone()).await;
    assert_eq!(status, 201, "{created}");
    let id = created["data"]["id"].as_str().unwrap();
    let mut expected = json!({
        "id": id,
        "action": "Texto reservado",
        "due_on": "2026-12-30",
        "due_time": "14:05",
        "contact": { "id": ana.id(), "name": "Ana Inventada", "whatsapp": "+5562900000001" },
        "deal": { "id": deal.id(), "property_title": null },
        "assignee": { "id": me.id, "name": "Rui Inventado" },
    });
    assert_eq!(created["data"], expected);
    let of_deal = format!("/follow-ups?assignee=me&deal_id={}", deal.id());
    let (_, listed) = send(&app, &broker, "GET", &of_deal, json!({})).await;
    assert_eq!(listed["data"], json!([expected]));

    let uri = format!("/follow-ups/{id}");
    body["due_time"] = Value::Null;
    expected["due_time"] = Value::Null;
    let (status, changed) = send(&app, &broker, "PUT", &uri, body.clone()).await;
    assert_eq!((status, &changed["data"]), (200, &expected));

    let complete = format!("{uri}/complete");
    let result = json!({ "kind": "call", "text": "Atendeu" });
    let (first, second) = tokio::join!(
        send(&app, &broker, "POST", &complete, result.clone()),
        send(&app, &broker, "POST", &complete, result.clone()),
    );
    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    assert_eq!(send(&app, &broker, "PUT", &uri, body).await.0, 409);
    assert_eq!(send(&app, &broker, "DELETE", &uri, json!({})).await.0, 409);
    let (_, listed) = send(&app, &broker, "GET", &of_deal, json!({})).await;
    assert_eq!(listed["meta"]["total"], 0);
    let timeline = format!("/deals/{}/timeline?type=record", deal.id());
    let (_, records) = send(&app, &broker, "GET", &timeline, json!({})).await;
    assert_eq!(records["meta"]["total"], 1);
    assert_eq!(records["data"][0]["text"], "Atendeu");
    assert_eq!(records["data"][0]["author"], "Rui Inventado");

    let audit: Vec<(String, String)> = sqlx::query_as(
        "SELECT concat(payload->>'entity', ' ', payload->>'action'), payload::text FROM kernel.outbox ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let written: Vec<&str> = audit.iter().map(|(what, _)| what.as_str()).collect();
    assert_eq!(
        written,
        [
            "follow_up created",
            "follow_up updated",
            "follow_up updated",
            "activity created"
        ]
    );
    for secret in ["reservado", "Atendeu", "Ana"] {
        assert!(audit.iter().all(|(_, text)| !text.contains(secret)));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_page_left_behind_does_not_undo_what_changed_elsewhere(pool: PgPool) {
    let owner = actor(Uuid::now_v7(), OWNER);
    let workspace_id = owner.workspace_id();
    let me = member(owner.user_id(), "Rui Inventado", true);
    let lia = member(Uuid::now_v7(), "Lia Inventada", true);
    let app = app(&pool, &[(workspace_id, &me), (workspace_id, &lia)]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let eva = insert_contact(&pool, workspace_id, "Eva Inventada").await;
    let deal = insert_deal(&pool, &[&ana, &eva]).await;
    let opened = json!({
        "action": "Visitar", "due_on": "2026-12-30", "due_time": "14:05",
        "assignee_id": me.id, "contact_id": ana.id(), "deal_id": deal.id(),
    });
    let with = |field: &str, value: Value| {
        let mut body = opened.clone();
        body[field] = value;
        body
    };
    for (field, value) in [
        ("action", json!("Ligar")),
        ("due_on", json!("2027-01-01")),
        ("due_time", Value::Null),
        ("assignee_id", json!(lia.id)),
        ("contact_id", json!(eva.id())),
        ("deal_id", Value::Null),
    ] {
        let (_, created) = send(&app, &owner, "POST", "/follow-ups", opened.clone()).await;
        let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());
        let mut elsewhere = with(field, value);
        elsewhere["seen"] = opened.clone();
        // The second time is the same save sent again: its page did not hear the first answer.
        let (status, saved) = send(&app, &owner, "PUT", &uri, elsewhere.clone()).await;
        assert_eq!(status, 200, "{field} {saved}");
        let before = stored(&pool).await;
        let again = send(&app, &owner, "PUT", &uri, elsewhere).await;
        assert_eq!(again, (200, saved.clone()), "{field}");

        let mut late = with("action", json!("Visitar com a chave"));
        late["seen"] = opened.clone();
        let (status, refused) = send(&app, &owner, "PUT", &uri, late.clone()).await;
        assert_eq!(status, 409, "{field}");
        assert_eq!(refused["error"]["code"], "refused");
        assert_eq!(
            refused["error"]["message"],
            "Este follow-up mudou em outro lugar. Feche, confira e edite de novo."
        );
        assert_eq!(stored(&pool).await, before, "{field}");

        // A page from before this field existed still saves over it.
        late.as_object_mut().unwrap().remove("seen");
        let (status, over) = send(&app, &owner, "PUT", &uri, late).await;
        assert_eq!(status, 200, "{field} {over}");
        assert_eq!(over["data"]["action"], "Visitar com a chave");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_change_between_the_reading_and_the_write_is_refused_only_when_compared(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let scope = Scope::everything_in(workspace_id);
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let due = (date!(2026 - 12 - 30), None);
    let id = insert(&pool, workspace_id, ana.id(), Uuid::now_v7(), due).await;
    let repository = PostgresFollowUpRepository::new(pool.clone());
    let read = async || repository.find(scope, id).await.unwrap().unwrap().follow_up;
    let moved = |follow_up: &FollowUp, due_on| {
        let data = FollowUpData {
            due_on,
            ..follow_up.data().clone()
        };
        follow_up.updated(data).unwrap()
    };
    let who = actor(workspace_id, BROKER);
    let save = async |before: &FollowUp, due_on, is_compared| {
        let after = moved(before, due_on);
        let event = follow_up_event(&who, AuditAction::Updated, Some(before), &after).unwrap();
        repository
            .update(scope, None, before, &after, is_compared, &event)
            .await
    };
    let read_before = read().await;
    assert!(
        save(&read_before, date!(2027 - 01 - 01), true)
            .await
            .is_ok()
    );

    let refused = save(&read_before, date!(2027 - 01 - 02), true).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    assert_eq!(read().await.data().due_on, date!(2027 - 01 - 01));

    assert!(
        save(&read_before, date!(2027 - 01 - 03), false)
            .await
            .is_ok()
    );
    assert_eq!(read().await.data().due_on, date!(2027 - 01 - 03));
}

async fn stored(pool: &PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM customers.follow_ups), (SELECT count(*) FROM kernel.outbox)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_action_answers_the_first_follow_up_and_writes_nothing(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let stranger = actor(Uuid::now_v7(), BROKER);
    let me = member(broker.user_id(), "Rui Inventado", true);
    let other = member(stranger.user_id(), "Lia Inventada", true);
    let accounts = [
        (broker.workspace_id(), &me),
        (stranger.workspace_id(), &other),
    ];
    let app = app(&pool, &accounts).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let eva = insert_contact(&pool, stranger.workspace_id(), "Eva Inventada").await;
    let body = |action_id: Option<Uuid>, action: &str| {
        json!({
            "action_id": action_id,
            "action": action,
            "due_on": "2026-12-30",
            "assignee_id": me.id,
            "contact_id": ana.id(),
        })
    };
    let code = Some(Uuid::now_v7());

    let first = send(&app, &broker, "POST", "/follow-ups", body(code, "Ligar")).await;
    assert_eq!(first.0, 201, "{}", first.1);
    let again = send(&app, &broker, "POST", "/follow-ups", body(code, "Ligar")).await;
    assert_eq!(again, first);
    let changed = send(&app, &broker, "POST", "/follow-ups", body(code, " ")).await;
    assert_eq!(changed, first);
    assert_eq!(stored(&pool).await, (1, 1));

    let mut theirs = body(code, "Visitar");
    theirs["assignee_id"] = json!(other.id);
    theirs["contact_id"] = json!(eva.id());
    let (status, theirs) = send(&app, &stranger, "POST", "/follow-ups", theirs).await;
    assert_eq!(status, 201, "{theirs}");
    assert_ne!(theirs["data"]["id"], first.1["data"]["id"]);
    assert_eq!(theirs["data"]["contact"]["name"], "Eva Inventada");
    for code in [Some(Uuid::now_v7()), None, None] {
        let sent = send(&app, &broker, "POST", "/follow-ups", body(code, "Ligar")).await;
        assert_eq!(sent.0, 201);
        assert_ne!(sent.1["data"]["id"], first.1["data"]["id"]);
    }
    assert_eq!(stored(&pool).await, (5, 5));

    let id = first.1["data"]["id"].as_str().unwrap();
    let complete = format!("/follow-ups/{id}/complete");
    assert_eq!(
        send(&app, &broker, "POST", &complete, json!({})).await.0,
        200
    );
    let mut done = send(&app, &broker, "POST", "/follow-ups", body(code, "Ligar")).await;
    // The same follow-up, which says that it was completed meanwhile.
    let is_completed = done.1["data"]
        .as_object_mut()
        .unwrap()
        .remove("is_completed");
    assert_eq!(is_completed, Some(json!(true)));
    assert_eq!(done, first);

    let removed = Some(Uuid::now_v7());
    let (_, created) = send(&app, &broker, "POST", "/follow-ups", body(removed, "Ligar")).await;
    let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());
    assert_eq!(send(&app, &broker, "DELETE", &uri, json!({})).await.0, 200);
    let before = stored(&pool).await;
    let gone = send(&app, &broker, "POST", "/follow-ups", body(removed, "Ligar")).await;
    assert_eq!(gone.0, 404);
    let colleague = actor(broker.workspace_id(), OWNER);
    let refused = send(&app, &colleague, "POST", "/follow-ups", body(code, "Ligar")).await;
    assert_eq!((refused.0, &refused.1), (404, &gone.1));
    let reader = actor(broker.workspace_id(), &["customer:read"]);
    let refused = send(&app, &reader, "POST", "/follow-ups", body(code, "Ligar")).await;
    assert_eq!(refused.0, 403);
    let mut invalid = body(None, "Ligar");
    invalid["action_id"] = json!("abc");
    let refused = send(&app, &broker, "POST", "/follow-ups", invalid).await;
    assert_eq!(refused.0, 422);
    assert_eq!(refused.1["error"]["field"], "action_id");
    assert_eq!(stored(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_same_action_at_the_same_time_registers_one_follow_up(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app(&pool, &[(broker.workspace_id(), &me)]).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    for round in 1..=5 {
        let body = json!({
            "action_id": Uuid::now_v7(),
            "action": "Ligar",
            "due_on": "2026-12-30",
            "assignee_id": me.id,
            "contact_id": ana.id(),
        });
        let (one, other) = both_past_the_first_reading(
            &pool,
            send(&app, &broker, "POST", "/follow-ups", body.clone()),
            send(&app, &broker, "POST", "/follow-ups", body.clone()),
        )
        .await;
        assert_eq!(one.0, 201, "{}", one.1);
        assert_eq!(one, other);
        assert_eq!(stored(&pool).await, (round, round));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_database_refuses_a_second_completion_and_its_activity(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let due = (date!(2026 - 12 - 30), None);
    let id = insert(&pool, workspace_id, ana.id(), Uuid::now_v7(), due).await;
    let repository = PostgresFollowUpRepository::new(pool.clone());
    let open = repository
        .find(Scope::everything_in(workspace_id), id)
        .await
        .unwrap()
        .unwrap();
    let now = clock::now();
    let completed = open.follow_up.completed(now).unwrap();
    let result = || {
        let data = ActivityData {
            author_id: None,
            occurred_at: now,
            content: ActivityContent::Record {
                target: ActivityTarget::Contact(ana.id()),
                kind: RecordKind::Call,
                text: None,
                amount_cents: None,
                proposal: None,
            },
        };
        Activity::new(workspace_id, data, now).unwrap()
    };

    let first = repository
        .complete(
            Scope::everything_in(workspace_id),
            &completed,
            Some(&result()),
            &[],
        )
        .await;
    let second = repository
        .complete(
            Scope::everything_in(workspace_id),
            &completed,
            Some(&result()),
            &[],
        )
        .await;

    assert!(first.is_ok());
    assert!(matches!(second, Err(UseCaseError::Conflict(_))));
    let written: i64 = sqlx::query_scalar("SELECT count(*) FROM customers.activities")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(written, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_follow_up_answers_422_on_its_field_and_writes_nothing(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let [workspace_id, other_workspace] = [broker.workspace_id(), Uuid::now_v7()];
    let me = member(broker.user_id(), "Rui Inventado", true);
    let left = member(Uuid::now_v7(), "Bia Inventada", false);
    let elsewhere = member(Uuid::now_v7(), "Caio Inventado", true);
    let app = app(
        &pool,
        &[
            (workspace_id, &me),
            (workspace_id, &left),
            (other_workspace, &elsewhere),
        ],
    )
    .await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let davi = insert_contact(&pool, workspace_id, "Davi Inventado").await;
    let deal_of_davi = insert_deal(&pool, &[&davi]).await;
    let stranger = insert_contact(&pool, other_workspace, "Eva Inventada").await;
    let deal_of_stranger = insert_deal(&pool, &[&stranger]).await;
    let body = json!({
        "action": "Ligar", "due_on": "2026-12-30", "assignee_id": me.id, "contact_id": ana.id(),
    });

    for (field, value) in [
        ("action", json!(" ")),
        ("action", json!("a".repeat(201))),
        ("due_on", json!("30/12/2026")),
        ("due_on", json!("1899-12-31")),
        ("due_time", json!("24:00")),
        ("due_time", json!("14:05:30")),
        ("assignee_id", json!(left.id)),
        ("assignee_id", json!(elsewhere.id)),
        ("assignee_id", json!(me.user_id)),
        ("assignee_id", json!("")),
        ("contact_id", json!(stranger.id())),
        ("contact_id", json!("")),
        ("deal_id", json!(deal_of_stranger.id())),
        ("deal_id", json!(deal_of_davi.id())),
    ] {
        let mut body = body.clone();
        body[field] = value.clone();
        let (status, answer) = send(&app, &broker, "POST", "/follow-ups", body).await;
        assert_eq!(status, 422, "{field} {value}");
        assert_eq!(answer["error"]["field"], field, "{value}");
    }
    let count = async || -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM customers.follow_ups), (SELECT count(*) FROM kernel.outbox)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(count().await, (0, 0));

    let (_, created) = send(&app, &broker, "POST", "/follow-ups", body.clone()).await;
    let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());
    for (field, value) in [
        ("assignee_id", json!(left.id)),
        ("contact_id", json!(stranger.id())),
        ("deal_id", json!(deal_of_stranger.id())),
        ("deal_id", json!(deal_of_davi.id())),
    ] {
        let mut body = body.clone();
        body[field] = value;
        let (status, answer) = send(&app, &broker, "PUT", &uri, body).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }
    let note = json!({ "kind": "note" });
    let (status, answer) = send(&app, &broker, "POST", &format!("{uri}/complete"), note).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("text")));
    assert_eq!(count().await, (1, 1));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_agenda_splits_late_today_and_next_and_keeps_the_order(pool: PgPool) {
    let [workspace_id, user_id] = [Uuid::now_v7(), Uuid::now_v7()];
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let today = date!(2026 - 12 - 22);
    let mut ids = Vec::new();
    for due in [
        (date!(2026 - 12 - 20), Some(time!(23:00))),
        (date!(2026 - 12 - 20), None),
        (today, Some(time!(22:29))),
        (today, Some(time!(22:30))),
        (today, None),
        (date!(2026 - 12 - 23), Some(time!(00:00))),
        (date!(2027 - 01 - 02), None),
    ] {
        ids.push(insert(&pool, workspace_id, ana.id(), user_id, due).await);
    }
    let repository = PostgresFollowUpRepository::new(pool);
    for (when, expected) in [
        (None, &ids[..]),
        (Some(FollowUpWhen::Late), &ids[..2]),
        (Some(FollowUpWhen::Today), &ids[2..5]),
        (Some(FollowUpWhen::UntilToday), &ids[..5]),
        (Some(FollowUpWhen::Next), &ids[5..]),
    ] {
        let filter = FollowUpFilter {
            now: datetime!(2026-12-23 01:30:40 UTC),
            when,
            period: None,
            assignee: None,
            contact_id: None,
            deal_id: None,
        };
        let list = async |page| {
            let (records, total) = repository
                .list(Scope::everything_in(workspace_id), &filter, page)
                .await
                .unwrap();
            let ids: Vec<Uuid> = records.iter().map(|record| record.follow_up.id()).collect();
            (ids, total)
        };
        let total = expected.len() as u64;
        assert_eq!(
            list(PageRequest::default()).await,
            (expected.to_vec(), total)
        );
        let second = PageRequest::new(Some(2), Some(1)).unwrap();
        assert_eq!(list(second).await, (vec![expected[1]], total));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_period_brings_its_days_whole_with_what_was_completed(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app(&pool, &[(broker.workspace_id(), &me)]).await;
    let ana = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let stranger = insert_contact(&pool, Uuid::now_v7(), "Bia Inventada").await;
    let mut ids = Vec::new();
    for day in [
        date!(2026 - 12 - 26),
        date!(2026 - 12 - 27),
        date!(2026 - 12 - 31),
        date!(2027 - 01 - 01),
        date!(2027 - 01 - 02),
        date!(2027 - 01 - 03),
    ] {
        ids.push(insert(&pool, ana.workspace_id(), ana.id(), me.user_id, (day, None)).await);
        insert(
            &pool,
            stranger.workspace_id(),
            stranger.id(),
            me.user_id,
            (day, None),
        )
        .await;
    }
    let completed = format!("/follow-ups/{}/complete", ids[1]);
    assert_eq!(
        send(&app, &broker, "POST", &completed, json!({})).await.0,
        200
    );
    for (id, change) in [
        (ids[2], "completed_at = now(), action = ''"),
        (ids[3], "deleted_at = now()"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE customers.follow_ups SET {change} WHERE id = $1"
        )))
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    }

    let week = "/follow-ups?from=2026-12-27&to=2027-01-02";
    let (status, listed) = send(&app, &broker, "GET", week, json!({})).await;
    assert_eq!((status, &listed["meta"]["total"]), (200, &json!(2)));
    assert_eq!(listed["data"][0]["id"], json!(ids[1]));
    assert_eq!(listed["data"][0]["is_completed"], json!(true));
    assert_eq!(listed["data"][1]["id"], json!(ids[4]));
    assert!(listed["data"][1].get("is_completed").is_none());

    let (_, open) = send(&app, &broker, "GET", "/follow-ups", json!({})).await;
    assert_eq!(open["meta"]["total"], 3);
    for (query, field) in [
        ("from=2026-12-27", "to"),
        ("to=2026-12-27", "from"),
        ("from=2026-12-27&to=2027-02-07", "to"),
    ] {
        let uri = format!("/follow-ups?{query}");
        let (status, refused) = send(&app, &broker, "GET", &uri, json!({})).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_follow_up_becomes_late_when_the_day_turns_in_sao_paulo(pool: PgPool) {
    let [workspace_id, user_id] = [Uuid::now_v7(), Uuid::now_v7()];
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let due = (date!(2026 - 12 - 22), Some(time!(10:00)));
    insert(&pool, workspace_id, ana.id(), user_id, due).await;
    let repository = PostgresFollowUpRepository::new(pool);
    for (now, late, today) in [
        (datetime!(2026-12-23 02:59:59 UTC), 0, 1),
        (datetime!(2026-12-23 03:00 UTC), 1, 0),
    ] {
        for (when, expected) in [(FollowUpWhen::Late, late), (FollowUpWhen::Today, today)] {
            let filter = FollowUpFilter {
                now,
                when: Some(when),
                period: None,
                assignee: None,
                contact_id: None,
                deal_id: None,
            };
            let scope = Scope::everything_in(workspace_id);
            let (_, total) = repository
                .list(scope, &filter, PageRequest::default())
                .await
                .unwrap();
            assert_eq!(total, expected, "{now}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn what_someone_left_behind_is_handed_over_by_a_manager(pool: PgPool) {
    let owner = actor(Uuid::now_v7(), OWNER);
    let workspace_id = owner.workspace_id();
    let me = member(owner.user_id(), "Rui Inventado", true);
    let left = member(Uuid::now_v7(), "Bia Inventada", false);
    let app = app(&pool, &[(workspace_id, &me), (workspace_id, &left)]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let due = (date!(2026 - 12 - 30), None);
    let id = insert(&pool, workspace_id, ana.id(), left.user_id, due).await;
    insert(&pool, workspace_id, ana.id(), me.user_id, due).await;

    let nobody = "/follow-ups?assignee=nobody";
    let (_, listed) = send(&app, &owner, "GET", nobody, json!({})).await;
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(listed["data"][0]["id"], json!(id));
    assert_eq!(listed["data"][0]["assignee"], Value::Null);
    let broker = actor(workspace_id, BROKER);
    assert_eq!(send(&app, &broker, "GET", nobody, json!({})).await.0, 403);
    let of_left = format!("/follow-ups?assignee={}", left.id);
    let (_, none) = send(&app, &owner, "GET", &of_left, json!({})).await;
    assert_eq!(none["meta"]["total"], 0);

    let body = json!({
        "action": "Ligar", "due_on": "2026-12-30", "assignee_id": me.id, "contact_id": ana.id(),
    });
    let (status, saved) = send(&app, &owner, "PUT", &format!("/follow-ups/{id}"), body).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["assignee"]["id"], json!(me.id));
    let (_, listed) = send(&app, &owner, "GET", nobody, json!({})).await;
    assert_eq!(listed["meta"]["total"], 0);
    let (_, mine) = send(&app, &owner, "GET", "/follow-ups?assignee=me", json!({})).await;
    assert_eq!(mine["meta"]["total"], 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_never_reaches_a_follow_up(pool: PgPool) {
    let stranger = actor(Uuid::now_v7(), OWNER);
    let me = member(stranger.user_id(), "Rui Inventado", true);
    let app = app(&pool, &[(stranger.workspace_id(), &me)]).await;
    let ana = insert_contact(&pool, Uuid::now_v7(), "Ana Inventada").await;
    let own = insert_contact(&pool, stranger.workspace_id(), "Bia Inventada").await;
    let due = (date!(2026 - 12 - 30), None);
    let id = insert(&pool, ana.workspace_id(), ana.id(), me.user_id, due).await;

    let of_ana = format!("/follow-ups?contact_id={}", ana.id());
    for uri in [
        "/follow-ups",
        "/follow-ups?assignee=me",
        "/follow-ups?assignee=nobody",
        "/follow-ups?from=2026-12-27&to=2027-01-02",
        &of_ana,
    ] {
        let (status, body) = send(&app, &stranger, "GET", uri, json!({})).await;
        assert_eq!((status, &body["meta"]["total"]), (200, &json!(0)), "{uri}");
    }
    let body = json!({
        "action": "Ligar", "due_on": "2026-12-30", "assignee_id": me.id, "contact_id": own.id(),
    });
    let uri = format!("/follow-ups/{id}");
    for (method, uri) in [
        ("PUT", uri.as_str()),
        ("DELETE", &uri),
        ("POST", &format!("{uri}/complete")),
        ("DELETE", "/follow-ups/nope"),
    ] {
        let (status, _) = send(&app, &stranger, method, uri, body.clone()).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
    let untouched: bool = sqlx::query_scalar(
        "SELECT completed_at IS NULL AND deleted_at IS NULL FROM customers.follow_ups WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(untouched);
}

#[sqlx::test(migrations = "./migrations")]
async fn follow_ups_leave_with_the_deal_or_the_contact_they_are_about(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app(&pool, &[(workspace_id, &me)]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let due = (date!(2026 - 12 - 30), None);
    let of_contact = insert(&pool, workspace_id, ana.id(), me.user_id, due).await;
    let of_deal = insert(&pool, workspace_id, ana.id(), me.user_id, due).await;
    sqlx::query("UPDATE customers.follow_ups SET deal_id = $1 WHERE id = $2")
        .bind(deal.id())
        .bind(of_deal)
        .execute(&pool)
        .await
        .unwrap();
    let open = async || {
        let (_, body) = send(&app, &broker, "GET", "/follow-ups", json!({})).await;
        let ids: Vec<Value> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|follow_up| follow_up["id"].clone())
            .collect();
        ids
    };
    assert_eq!(open().await, [json!(of_contact), json!(of_deal)]);

    sqlx::query("UPDATE customers.contacts SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(open().await, [json!(of_deal)]);
    sqlx::query("UPDATE customers.deals SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert!(open().await.is_empty());
    for id in [of_contact, of_deal] {
        let uri = format!("/follow-ups/{id}/complete");
        assert_eq!(send(&app, &broker, "POST", &uri, json!({})).await.0, 404);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_follow_up_has_the_number_of_a_customer_who_is_still_registered(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), BROKER);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app(&pool, &[(workspace_id, &me)]).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let eva = insert_contact(&pool, workspace_id, "Eva Inventada").await;
    let deal = insert_deal(&pool, &[&ana, &eva]).await;
    let due = (date!(2026 - 12 - 30), None);
    let id = insert(&pool, workspace_id, ana.id(), me.user_id, due).await;
    sqlx::query("UPDATE customers.follow_ups SET deal_id = $1 WHERE id = $2")
        .bind(deal.id())
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let becomes = async |state: &str| {
        let sql = format!("UPDATE customers.contacts SET {state} WHERE id = $1");
        let query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(ana.id());
        query.execute(&pool).await.unwrap();
    };
    let number = async || {
        let (_, listed) = send(&app, &broker, "GET", "/follow-ups", json!({})).await;
        assert_eq!(listed["meta"]["total"], 1, "{listed}");
        let contact = &listed["data"][0]["contact"];
        assert_eq!(contact["id"], json!(ana.id()));
        contact["whatsapp"].clone()
    };

    // The second time, after they were taken out of the deal: it changes nothing for who sees the record.
    for _ in 0..2 {
        assert_eq!(number().await, "+5562900000001");
        for state in [
            "deleted_at = now()",
            "transferred_at = now()",
            "anonymized_at = now(), deleted_at = now()",
        ] {
            becomes(state).await;
            assert_eq!(number().await, Value::Null, "{state}");
            becomes("anonymized_at = NULL, deleted_at = NULL, transferred_at = NULL").await;
        }
        sqlx::query("DELETE FROM customers.deal_parties WHERE contact_id = $1")
            .bind(ana.id())
            .execute(&pool)
            .await
            .unwrap();
    }
}

const VISITOR: &[&str] = &["customer:read", "customer:write", "property:read"];

fn visit_to(property_id: Option<Uuid>, member: &Member, contact_id: Uuid) -> Value {
    json!({
        "action": "Visita: Casa no Bueno", "due_on": "2026-12-30", "due_time": "10:00",
        "assignee_id": member.id, "contact_id": contact_id,
        "visit": { "property_id": property_id, "note": "Chave na portaria" },
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn a_visit_is_scheduled_moved_and_its_result_goes_to_the_timeline(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), VISITOR);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let house = registered_property();
    let properties = InMemoryPropertyDirectory::default().with(workspace_id, house.clone());
    let app = app_with(&pool, &[(workspace_id, &me)], properties, true).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let timeline = format!("/deals/{}/timeline?type=record", deal.id());

    for (outcome, kind, line) in [
        (
            "happened",
            "visit",
            "Aconteceu. Visita: Casa no Bueno, 02/12/2026 às 16:30.",
        ),
        (
            "missed",
            "note",
            "Não aconteceu. Visita: Casa no Bueno, 02/12/2026 às 16:30.",
        ),
        (
            "cancelled",
            "note",
            "Foi cancelada. Visita: Casa no Bueno, 02/12/2026 às 16:30.",
        ),
    ] {
        let mut opened = visit_to(Some(house.id), &me, ana.id());
        opened["deal_id"] = json!(deal.id());
        let (status, created) = send(&app, &broker, "POST", "/follow-ups", opened.clone()).await;
        assert_eq!(status, 201, "{created}");
        let expected = json!({
            "property_id": house.id, "property_code": "IM-0001", "note": "Chave na portaria",
        });
        assert_eq!(created["data"]["visit"], expected);
        let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());

        let mut moved = opened.clone();
        moved["due_on"] = json!("2026-12-02");
        moved["due_time"] = json!("16:30");
        moved["seen"] = opened.clone();
        let (status, saved) = send(&app, &broker, "PUT", &uri, moved.clone()).await;
        assert_eq!((status, &saved["data"]["visit"]), (200, &expected));

        // Who still had the old day on the screen says nothing about the new one.
        let complete = format!("{uri}/complete");
        let mut result = json!({ "visit_outcome": outcome, "text": "Texto reservado" });
        result["seen"] = opened.clone();
        let before = stored(&pool).await;
        let (status, late) = send(&app, &broker, "POST", &complete, result.clone()).await;
        assert_eq!((status, &late["error"]["code"]), (409, &json!("refused")));
        assert_eq!(stored(&pool).await, before);
        moved.as_object_mut().unwrap().remove("seen");
        result["seen"] = moved;
        let (first, second) = tokio::join!(
            send(&app, &broker, "POST", &complete, result.clone()),
            send(&app, &broker, "POST", &complete, result.clone()),
        );
        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(statuses, [200, 409]);
        // Sent again after a lost answer: it is already done, and nothing is written twice.
        let before = stored(&pool).await;
        let (status, again) = send(&app, &broker, "POST", &complete, result).await;
        assert_eq!((status, &again["error"]["code"]), (409, &json!("conflict")));
        assert_eq!(stored(&pool).await, before);

        let (_, records) = send(&app, &broker, "GET", &timeline, json!({})).await;
        let ours: Vec<&Value> = records["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|record| record["text"].as_str().unwrap().starts_with(line))
            .collect();
        assert_eq!(ours.len(), 1, "{records}");
        assert_eq!(ours[0]["kind"], kind);
        assert_eq!(ours[0]["text"], format!("{line}\nTexto reservado"));
    }

    let audit: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM kernel.outbox")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        audit
            .iter()
            .any(|text| text.contains(&house.id.to_string()))
    );
    for secret in ["Bueno", "portaria", "reservado", "Ana"] {
        assert!(
            audit.iter().all(|text| !text.contains(secret)),
            "{secret}: {audit:?}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_visit_of_a_day_to_come_did_not_happen_yet(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), VISITOR);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app_with(&pool, &[(workspace_id, &me)], Default::default(), true).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let today = clock::business_date(clock::now());
    // Two days on, so that midnight during the test changes nothing.
    let later = today + time::Duration::days(2);
    for (day, outcome, expected) in [
        (later, "happened", 422),
        (later, "missed", 200),
        (later, "cancelled", 200),
        (today, "happened", 200),
    ] {
        let mut visit = visit_to(None, &me, ana.id());
        visit["due_on"] = json!(day.to_string());
        visit["due_time"] = json!("23:59");
        let (_, created) = send(&app, &broker, "POST", "/follow-ups", visit).await;
        let id = created["data"]["id"].as_str().unwrap();
        let uri = format!("/follow-ups/{id}/complete");
        let result = json!({ "visit_outcome": outcome });
        let before = stored(&pool).await;
        let (status, answer) = send(&app, &broker, "POST", &uri, result).await;
        assert_eq!(status, expected, "{day} {outcome} {answer}");
        if status == 422 {
            assert_eq!(answer["error"]["field"], "visit_outcome");
            assert_eq!(stored(&pool).await, before);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_visit_that_changed_elsewhere_is_not_written_over(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), VISITOR);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let [house, flat] = [registered_property(), registered_property()];
    let properties = InMemoryPropertyDirectory::default()
        .with(workspace_id, house.clone())
        .with(workspace_id, flat.clone());
    let app = app_with(&pool, &[(workspace_id, &me)], properties, true).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let opened = visit_to(Some(house.id), &me, ana.id());
    for visit in [
        json!({ "property_id": flat.id, "note": "Chave na portaria" }),
        json!({ "property_id": house.id, "note": "Levar a proposta" }),
        json!({}),
    ] {
        let (_, created) = send(&app, &broker, "POST", "/follow-ups", opened.clone()).await;
        let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());
        let mut elsewhere = opened.clone();
        elsewhere["visit"] = visit.clone();
        assert_eq!(send(&app, &broker, "PUT", &uri, elsewhere).await.0, 200);

        let mut late = opened.clone();
        late["due_on"] = json!("2027-01-05");
        late["seen"] = opened.clone();
        let (status, refused) = send(&app, &broker, "PUT", &uri, late.clone()).await;
        assert_eq!(status, 409, "{visit} {refused}");

        // A page from before visits existed neither sends nor compares it, and keeps it.
        late.as_object_mut().unwrap().remove("visit");
        late["seen"].as_object_mut().unwrap().remove("visit");
        let (status, saved) = send(&app, &broker, "PUT", &uri, late).await;
        assert_eq!(status, 200, "{saved}");
        for (field, value) in visit.as_object().unwrap() {
            assert_eq!(&saved["data"]["visit"][field], value);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn another_place_typed_in_a_page_without_visits_undoes_the_link_and_keeps_the_note(
    pool: PgPool,
) {
    let broker = actor(Uuid::now_v7(), VISITOR);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let house = registered_property();
    let properties = InMemoryPropertyDirectory::default().with(workspace_id, house.clone());
    let app = app_with(&pool, &[(workspace_id, &me)], properties, true).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let mut body = visit_to(Some(house.id), &me, ana.id());
    let (_, created) = send(&app, &broker, "POST", "/follow-ups", body.clone()).await;
    let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());
    body.as_object_mut().unwrap().remove("visit");
    for (action, property_id) in [
        (" Visita: Casa no Bueno ", json!(house.id)),
        ("Visita: Casa no Centro", Value::Null),
        ("Visita: Casa no Centro", Value::Null),
    ] {
        body["action"] = json!(action);
        let (status, saved) = send(&app, &broker, "PUT", &uri, body.clone()).await;
        assert_eq!(status, 200, "{saved}");
        assert_eq!(saved["data"]["visit"]["property_id"], property_id);
        assert_eq!(saved["data"]["visit"]["note"], "Chave na portaria");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_visit_moved_between_the_reading_and_the_result_is_a_conflict(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), VISITOR);
    let workspace_id = broker.workspace_id();
    let me = member(broker.user_id(), "Rui Inventado", true);
    let app = app_with(&pool, &[(workspace_id, &me)], Default::default(), true).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let visit = visit_to(None, &me, ana.id());
    let (_, created) = send(&app, &broker, "POST", "/follow-ups", visit.clone()).await;
    let id: Uuid = created["data"]["id"].as_str().unwrap().parse().unwrap();
    let scope = Scope::everything_in(workspace_id);
    let repository = PostgresFollowUpRepository::new(pool.clone());
    let read = repository.find(scope, id).await.unwrap().unwrap().follow_up;
    let completed = read.completed(clock::now()).unwrap();
    let mut moved = visit;
    moved["due_time"] = json!("11:00");
    let uri = format!("/follow-ups/{id}");
    assert_eq!(send(&app, &broker, "PUT", &uri, moved).await.0, 200);

    let late = repository.complete(scope, &completed, None, &[]).await;

    assert!(matches!(late, Err(UseCaseError::Conflict(_))));
    let read = repository.find(scope, id).await.unwrap().unwrap().follow_up;
    assert_eq!(read.completed_at(), None);
}

#[sqlx::test(migrations = "./migrations")]
async fn what_is_not_allowed_in_a_visit_answers_422_and_writes_nothing(pool: PgPool) {
    let broker = actor(Uuid::now_v7(), VISITOR);
    let [workspace_id, elsewhere] = [broker.workspace_id(), Uuid::now_v7()];
    let without_properties = actor(workspace_id, BROKER);
    let reader = actor(workspace_id, &["customer:read"]);
    let me = member(broker.user_id(), "Rui Inventado", true);
    let house = registered_property();
    let [removed, erased, leaving, stranger] = [
        RegisteredProperty {
            is_removed: true,
            ..registered_property()
        },
        RegisteredProperty {
            is_anonymized: true,
            ..registered_property()
        },
        RegisteredProperty {
            is_leaving: true,
            ..registered_property()
        },
        registered_property(),
    ];
    let refused = [&removed, &erased, &leaving, &stranger].map(|property| property.id);
    let properties = InMemoryPropertyDirectory::default()
        .with(workspace_id, house.clone())
        .with(workspace_id, removed)
        .with(workspace_id, erased)
        .with(workspace_id, leaving)
        .with(elsewhere, stranger);
    let members = [(workspace_id, &me)];
    let app_on = app_with(&pool, &members, properties, true).await;
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let visit = |property_id| visit_to(property_id, &me, ana.id());

    let mut answers = Vec::new();
    for id in refused {
        answers.push(send(&app_on, &broker, "POST", "/follow-ups", visit(Some(id))).await);
    }
    let of_house = visit(Some(house.id));
    answers.push(
        send(
            &app_on,
            &without_properties,
            "POST",
            "/follow-ups",
            of_house.clone(),
        )
        .await,
    );
    for answer in &answers {
        assert_eq!(answer, &answers[0]);
        assert_eq!(answer.0, 422);
        assert_eq!(answer.1["error"]["field"], "property_id");
    }
    let denied = send(&app_on, &reader, "POST", "/follow-ups", visit(None)).await;
    assert_eq!(denied.0, 403);
    let mut untimed = visit(None);
    untimed["due_time"] = Value::Null;
    let mut long = visit(None);
    long["visit"]["note"] = json!("a".repeat(501));
    for (body, field) in [(untimed, "due_time"), (long, "note")] {
        let (status, answer) = send(&app_on, &broker, "POST", "/follow-ups", body).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }
    assert_eq!(stored(&pool).await, (0, 0));

    let mut plain = visit(None);
    plain.as_object_mut().unwrap().remove("visit");
    let (_, created) = send(&app_on, &broker, "POST", "/follow-ups", plain).await;
    assert_eq!(created["data"].get("visit"), None);
    let uri = format!("/follow-ups/{}", created["data"]["id"].as_str().unwrap());
    let (status, answer) = send(&app_on, &broker, "PUT", &uri, visit(None)).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("visit")));
    let complete = format!("{uri}/complete");
    let result = json!({ "visit_outcome": "happened" });
    let (status, answer) = send(&app_on, &broker, "POST", &complete, result).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("visit_outcome"))
    );

    // Turned off, what was scheduled goes on as a visit, and nothing new is.
    let (_, scheduled) = send(&app_on, &broker, "POST", "/follow-ups", of_house.clone()).await;
    let app_off = app(&pool, &members).await;
    let before = stored(&pool).await;
    let (status, answer) = send(&app_off, &broker, "POST", "/follow-ups", of_house.clone()).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("visit")));
    assert_eq!(stored(&pool).await, before);
    let uri = format!("/follow-ups/{}", scheduled["data"]["id"].as_str().unwrap());
    let mut moved = of_house;
    moved["due_time"] = json!("11:00");
    let (status, saved) = send(&app_off, &broker, "PUT", &uri, moved).await;
    assert_eq!(status, 200, "{saved}");
    let filter = format!("/follow-ups?contact_id={}", ana.id());
    let (_, listed) = send(&app_off, &broker, "GET", &filter, json!({})).await;
    assert_eq!(listed["meta"]["total"], 2);
    let shown = listed["data"].as_array().unwrap().iter();
    let visits: Vec<&Value> = shown.filter_map(|one| one.get("visit")).collect();
    assert_eq!(visits.len(), 1, "{listed}");
    assert_eq!(visits[0]["note"], "Chave na portaria");
    let result = json!({ "visit_outcome": "missed" });
    let complete = format!("{uri}/complete");
    let (status, _) = send(&app_off, &broker, "POST", &complete, result).await;
    assert_eq!(status, 200);
}
