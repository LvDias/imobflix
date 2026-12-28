use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Document, DocumentType, InMemoryStorage, Storage, clock};
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::application::ports::fakes::{InMemoryLimits, InMemoryMemberDirectory};
use crate::enterprise::entities::{Contact, ContactData};
use crate::enterprise::value_objects::{Rg, WhatsApp};
use crate::infra::database::contacts;
use crate::test_support::{
    actor, broker, encryption, full_contact_data, insert_contact, insert_deal,
};

const MANAGER: &[&str] = &[
    "customer:read",
    "customer:write",
    "customer:document",
    "customer:manage",
];

async fn app(pool: &PgPool, storage: Arc<InMemoryStorage>) -> Router {
    shared_kernel::migrate(pool).await.unwrap();
    crate::infra::http::router(&CustomersContext {
        property_directory: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        property_lock: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        managers: Arc::new(crate::infra::database::TheseManagers::default()),
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(InMemoryMemberDirectory::default()),
        passwords: Arc::new(crate::application::ports::fakes::FakePasswordCheck),
        limits: Arc::new(InMemoryLimits::default()),
        deal_stopped_after_days: 7,
        storage,
        properties: crate::test_support::no_properties(),
        site_form_limits: Default::default(),
        departures: Default::default(),
        referrals_enabled: false,
        visits_enabled: false,
        property_visits_enabled: false,
        property_match_enabled: false,
        proposals_enabled: false,
        rent_funnel_enabled: false,
        owner_notice_retention: None,
    })
}

async fn send(app: &Router, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let app = app.clone().layer(Extension(who.clone()));
    let response = app.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn insert_full(pool: &PgPool, workspace_id: Uuid) -> Contact {
    let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, None)
        .await
        .unwrap();
    contact
}

#[sqlx::test(migrations = "./migrations")]
async fn merged_exported_and_anonymized_over_http(pool: PgPool) {
    let storage = Arc::new(InMemoryStorage::default());
    let app = app(&pool, storage.clone()).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert_full(&pool, workspace_id).await;
    let deal = insert_deal(&pool, &[&removed]).await;
    let key = "contact-documents/a.pdf";
    storage
        .put(workspace_id, key, vec![1], "application/pdf")
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, \
         content_type, size_bytes, created_at, updated_at) \
         VALUES ($1, $2, $3, 'cpf', 'cpf.pdf', $4, 'application/pdf', 1, now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(removed.id())
    .bind(key)
    .execute(&pool)
    .await
    .unwrap();
    let uri = |contact: &Contact, action: &str| format!("/contacts/{}{action}", contact.id());
    let body =
        |version: i64| json!({ "version": 1, "other_id": removed.id(), "other_version": version });

    let comparison = uri(&kept, "/merge-comparison");
    let (status, compared) = send(&app, &manager, "POST", &comparison, body(1)).await;
    assert_eq!(status, 200, "{compared}");
    assert_eq!(compared, json!({ "data": { "different": [] } }));
    let merge = uri(&kept, "/merge");
    let (status, stale) = send(&app, &manager, "POST", &merge, body(9)).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));
    let (status, merged) = send(&app, &manager, "POST", &merge, body(1)).await;
    assert_eq!(status, 200, "{merged}");
    assert_eq!(merged["data"], json!({ "id": kept.id(), "version": 2 }));
    let (status, _) = send(&app, &manager, "GET", &uri(&removed, ""), json!({})).await;
    assert_eq!(status, 404);

    let (status, export) = send(&app, &manager, "POST", &uri(&kept, "/exports"), json!({})).await;
    assert_eq!(status, 200, "{export}");
    let data = &export["data"];
    assert_eq!(data["contact"]["document"]["number"], "52998224725");
    assert_eq!(data["contact"]["rg"], "1234567");
    assert_eq!(data["merged_contacts"][0]["name"], "Ana Inventada");
    assert_eq!(data["deals"][0]["id"], json!(deal.id()));
    assert_eq!(data["deals"][0]["role"], "buyer");
    assert_eq!(data["files"][0]["file_name"], "cpf.pdf");
    assert_eq!(data["files"][0]["is_removed"], false);
    assert!(!export.to_string().contains(key));

    let anonymize = uri(&kept, "/anonymize");
    let (status, wrong) = send(&app, &manager, "POST", &anonymize, json!({ "name": "Bia" })).await;
    assert_eq!((status, &wrong["error"]["field"]), (422, &json!("name")));
    let name = json!({ "name": " ANA  i. " });
    let (status, _) = send(&app, &manager, "POST", &anonymize, name.clone()).await;
    assert_eq!(status, 204);
    assert!(storage.get(workspace_id, key).is_none());
    let (status, shown) = send(&app, &manager, "GET", &uri(&kept, ""), json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(shown["data"]["name"], "Pessoa removida");
    assert_eq!(
        shown["data"]["anonymized_on"],
        json!(clock::business_date(clock::now()).to_string())
    );
    let card = format!("/deals/{}", deal.id());
    let (_, card) = send(&app, &manager, "GET", &card, json!({})).await;
    assert_eq!(card["data"]["parties"][0]["name"], "Pessoa removida");
    let (_, list) = send(&app, &manager, "GET", "/contacts", json!({})).await;
    assert_eq!(list["meta"]["total"], 0);
    for (method, action, body) in [
        ("POST", "/anonymize", name),
        ("POST", "/exports", json!({})),
        ("PATCH", "", json!({ "version": 3, "notes": "x" })),
        ("DELETE", "", json!({})),
        ("GET", "/timeline", json!({})),
    ] {
        let (status, _) = send(&app, &manager, method, &uri(&kept, action), body).await;
        assert_eq!(status, 404, "{method} {action}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn each_refusal_says_what_the_screen_needs(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let deal = insert_deal(&pool, &[&ana, &bia]).await;
    sqlx::query(
        "UPDATE customers.deal_parties SET role = 'seller' WHERE deal_id = $1 AND contact_id = $2",
    )
    .bind(deal.id())
    .bind(bia.id())
    .execute(&pool)
    .await
    .unwrap();
    let merge = format!("/contacts/{}/merge", ana.id());
    let body = json!({ "version": 1, "other_id": bia.id(), "other_version": 1 });

    let (status, refused) = send(&app, &manager, "POST", &merge, body.clone()).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["code"], "opposite_sides");
    assert_eq!(refused["error"]["deal"]["id"], json!(deal.id()));

    sqlx::query(
        "UPDATE customers.deals SET closing_id = id, closed_on = current_date WHERE id = $1",
    )
    .bind(deal.id())
    .execute(&pool)
    .await
    .unwrap();
    let anonymize = format!("/contacts/{}/anonymize", ana.id());
    let with_null = json!({ "name": format!("{}\0", ana.data().name) });
    let (status, refused) = send(&app, &manager, "POST", &anonymize, with_null).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["code"], "validation_error");
    let name = json!({ "name": ana.data().name });
    let (status, refused) = send(&app, &manager, "POST", &anonymize, name.clone()).await;
    assert_eq!(status, 409);
    assert_eq!(refused["error"]["code"], "retention_period");
    for field in ["closed_on", "allowed_on"] {
        assert_eq!(refused["error"][field].as_str().unwrap().len(), 10);
    }

    let exports = format!("/contacts/{}/exports", ana.id());
    let broker = actor(
        workspace_id,
        &["customer:read", "customer:write", "customer:document"],
    );
    let stranger = actor(Uuid::now_v7(), MANAGER);
    for (who, expected) in [(&broker, 403), (&stranger, 404)] {
        for (uri, body) in [
            (&merge, body.clone()),
            (&anonymize, name.clone()),
            (&exports, json!({})),
        ] {
            let (status, _) = send(&app, who, "POST", uri, body).await;
            assert_eq!(status, expected, "{uri}");
        }
    }
    let foreign = ContactData::named("Caio".into(), ana.data().whatsapp.clone(), clock::now());
    let foreign = Contact::new(stranger.workspace_id(), foreign, clock::now()).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &foreign, None)
        .await
        .unwrap();
    drop(conn);
    let body = json!({ "version": 1, "other_id": foreign.id(), "other_version": 1 });
    let (status, _) = send(&app, &manager, "POST", &merge, body).await;
    assert_eq!(status, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_comparison_names_what_differs_and_shows_no_number(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    let other = ContactData {
        document: Some(Document::parse(DocumentType::Cpf, "11144477735").unwrap()),
        rg: Some(Rg::parse("7654367").unwrap()),
        ..full_contact_data()
    };
    let other = Contact::new(workspace_id, other, clock::now()).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &other, None)
        .await
        .unwrap();
    drop(conn);
    let uri = format!("/contacts/{}/merge-comparison", ana.id());
    let body =
        |version: i64| json!({ "version": 1, "other_id": other.id(), "other_version": version });

    let (status, compared) = send(&app, &manager, "POST", &uri, body(1)).await;

    assert_eq!(status, 200, "{compared}");
    assert_eq!(
        compared,
        json!({ "data": { "different": ["document", "rg"] } })
    );
    let without_documents = actor(workspace_id, &["customer:write", "customer:manage"]);
    let stranger = actor(Uuid::now_v7(), MANAGER);
    for (who, version, expected) in [
        (&manager, 9, 409),
        (&without_documents, 1, 403),
        (&stranger, 1, 404),
    ] {
        let (status, _) = send(&app, who, "POST", &uri, body(version)).await;
        assert_eq!(status, expected);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_form_opened_before_the_erasure_cannot_write_the_text_back(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let comment = json!({
        "deal_id": deal.id(), "kind": "note", "text": "Texto reservado",
        "occurred_at": "2026-01-10T12:00:00Z",
    });
    let (status, _) = send(&app, &manager, "POST", "/activities", comment).await;
    assert_eq!(status, 201);
    let timeline = format!("/deals/{}/timeline?type=record", deal.id());
    let (_, read) = send(&app, &manager, "GET", &timeline, json!({})).await;
    let read = &read["data"][0];
    let uri = format!("/activities/{}", read["id"].as_str().unwrap());
    let anonymize = format!("/contacts/{}/anonymize", ana.id());
    let (status, preview) = send(&app, &manager, "GET", &anonymize, json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(
        preview["data"],
        json!({ "rentals": [], "erased_rental_files": [], "leaving_units": [], "rentals_with_money": [], "deals_with_other_people": [], "properties": [], "kept_property_files": [], "kept_property_photos": [],
            "kept_property_authorizations": [], "erased_property_authorizations": [],
            "contest_until": null, "same_person": [], "arrived_from": [],
            "erases_waiting_files": false, "kept_until": null, "waits_for_rental": false })
    );
    let name = json!({ "name": ana.data().name });
    assert_eq!(send(&app, &manager, "POST", &anonymize, name).await.0, 204);

    let old_form = json!({
        "version": read["version"], "kind": read["kind"], "text": read["text"],
        "occurred_at": read["occurred_at"],
    });
    let (status, refused) = send(&app, &manager, "PUT", &uri, old_form).await;

    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("conflict"))
    );
    let kept: i64 =
        sqlx::query_scalar("SELECT count(*) FROM customers.activities WHERE body IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, 0);
    let without_version = json!({ "kind": "call", "occurred_at": read["occurred_at"] });
    let (status, _) = send(&app, &manager, "PUT", &uri, without_version).await;
    assert_eq!(status, 422);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_loss_reason_is_exported_only_when_nobody_else_is_in_the_deal(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert_full(&pool, workspace_id).await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    insert_deal(&pool, &[&ana]).await;
    insert_deal(&pool, &[&ana, &bia]).await;
    sqlx::query("UPDATE customers.deals SET loss_reason = 'price'")
        .execute(&pool)
        .await
        .unwrap();
    let uri = format!("/contacts/{}/exports", ana.id());
    let (_, export) = send(&app, &actor(workspace_id, MANAGER), "POST", &uri, json!({})).await;
    let reasons = [0, 1].map(|deal| &export["data"]["deals"][deal]["loss_reason"]);
    assert_eq!(reasons, [&json!("price"), &Value::Null]);
    assert_eq!(export["data"]["deals"][1]["has_other_people"], true);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_customer_removed_from_the_list_is_found_exported_and_erased(pool: PgPool) {
    let storage = Arc::new(InMemoryStorage::default());
    let app = app(&pool, storage.clone()).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    let key = "contact-documents/a.pdf";
    let stored = storage.put(workspace_id, key, vec![1], "application/pdf");
    stored.await.unwrap();
    sqlx::query(
        "INSERT INTO customers.contact_documents (id, workspace_id, deal_id, kind, file_name, storage_key, \
         content_type, size_bytes, created_at, updated_at) \
         VALUES ($1, $2, $3, 'cpf', 'cpf.pdf', $4, 'application/pdf', 1, now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(deal.id())
    .bind(key)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE customers.deals SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let uri = |contact: &Contact, action: &str| format!("/contacts/{}{action}", contact.id());
    let removed = async |query: &str| {
        let uri = format!("/contacts/removed{query}");
        let (status, listed) = send(&app, &manager, "GET", &uri, json!({})).await;
        assert_eq!(status, 200, "{listed}");
        let names = listed["data"].as_array().unwrap().iter();
        let names: Vec<Value> = names.map(|contact| contact["name"].clone()).collect();
        (names, listed["meta"]["total"].clone())
    };
    assert_eq!(removed("").await, (vec![], json!(0)));
    for contact in [&ana, &bia] {
        let (status, _) = send(&app, &manager, "DELETE", &uri(contact, ""), json!({})).await;
        assert!(status < 300, "{status}");
    }

    let whatsapp = ana.data().whatsapp.as_e164();
    let (_, listed) = send(&app, &manager, "GET", "/contacts/removed", json!({})).await;
    let shown = &listed["data"][1];
    assert_eq!(shown["id"], json!(ana.id()));
    let last = &whatsapp[whatsapp.len() - 4..];
    assert_eq!(shown["whatsapp_last_digits"], last);
    assert_eq!(shown.as_object().unwrap().len(), 6, "nothing else is shown");
    assert_eq!(shown["takes_a_request"], false);
    assert_eq!(shown["has_open_request"], false);
    let ana_name = json!(ana.data().name);
    let only_ana = (vec![ana_name.clone()], json!(1));
    let whole = format!("?text={}", whatsapp.trim_start_matches('+'));
    assert_eq!(removed("?text=ANA%20inv").await, only_ana);
    let by_phone = removed(&whole).await;
    assert!(by_phone.0.contains(&ana_name), "{by_phone:?}");
    assert_eq!(removed("?text=ninguem").await, (vec![], json!(0)));
    assert_eq!(removed("?text=11900000000").await, (vec![], json!(0)));
    assert_eq!(
        removed("?per_page=1").await,
        (vec![json!("Bia Inventada")], json!(2))
    );
    assert_eq!(
        removed("?per_page=1&page=2").await,
        (vec![ana_name], json!(2))
    );

    let (status, export) = send(&app, &manager, "POST", &uri(&ana, "/exports"), json!({})).await;
    assert_eq!(status, 200, "{export}");
    assert_eq!(export["data"]["contact"]["rg"], "1234567");
    assert_eq!(export["data"]["files_of_removed_deals"], 1);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%' || $1 || '%' \
         AND payload::text LIKE '%export%'",
    )
    .bind(ana.id().to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    let anonymize = uri(&ana, "/anonymize");
    let (status, _) = send(&app, &manager, "GET", &anonymize, json!({})).await;
    assert_eq!(status, 200);
    let (status, _) = send(&app, &manager, "POST", &anonymize, json!({ "name": "Bia" })).await;
    assert_eq!(status, 422);
    for (method, action, body) in [
        ("GET", "", json!({})),
        ("PATCH", "", json!({ "version": 2, "notes": "x" })),
        ("DELETE", "", json!({})),
        ("GET", "/timeline", json!({})),
        ("POST", "/reveals", json!({ "field": "document" })),
    ] {
        let (status, _) = send(&app, &manager, method, &uri(&ana, action), body).await;
        assert_eq!(status, 404, "{method} {action}");
    }
    let live = insert_contact(&pool, workspace_id, "Caio Inventado").await;
    for (stays, goes, version, other_version) in [(&live, &ana, 1, 2), (&ana, &live, 2, 1)] {
        let body =
            json!({ "version": version, "other_id": goes.id(), "other_version": other_version });
        let (status, _) = send(&app, &manager, "POST", &uri(stays, "/merge"), body).await;
        assert_eq!(status, 404, "a removed customer takes part in no merge");
    }
    assert!(storage.get(workspace_id, key).is_some());

    let name = json!({ "name": ana.data().name });
    let (one, other) = tokio::join!(
        send(&app, &manager, "POST", &anonymize, name.clone()),
        send(&app, &manager, "POST", &anonymize, name),
    );
    let mut answers = [one.0, other.0];
    answers.sort_unstable();
    assert_eq!(answers, [204, 404]);
    assert!(storage.get(workspace_id, key).is_none());
    assert_eq!(removed("").await, (vec![json!("Bia Inventada")], json!(1)));
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers.contacts WHERE id = $1 AND (document IS NOT NULL OR whatsapp <> '')",
    )
    .bind(ana.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
    let (_, list) = send(&app, &manager, "GET", "/contacts", json!({})).await;
    assert_eq!(list["meta"]["total"], 1, "only the live one");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_removed_customer_keeps_every_rule_of_the_erasure(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    let kept = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let merged = insert_contact(&pool, workspace_id, "Bia I.").await;
    let deal = insert_deal(&pool, &[&ana]).await;
    sqlx::query(
        "UPDATE customers.deals SET closing_id = id, closed_on = current_date, deleted_at = now() \
         WHERE id = $1",
    )
    .bind(deal.id())
    .execute(&pool)
    .await
    .unwrap();
    let uri = |contact: &Contact, action: &str| format!("/contacts/{}{action}", contact.id());
    let body = json!({ "version": 1, "other_id": merged.id(), "other_version": 1 });
    let (status, _) = send(&app, &manager, "POST", &uri(&kept, "/merge"), body).await;
    assert_eq!(status, 200);
    let (status, _) = send(&app, &manager, "DELETE", &uri(&ana, ""), json!({})).await;
    assert!(status < 300, "{status}");

    let list = async |who: &Actor| {
        let (status, listed) = send(&app, who, "GET", "/contacts/removed", json!({})).await;
        (status, listed["meta"]["total"].clone())
    };
    let broker = actor(
        workspace_id,
        &["customer:read", "customer:write", "customer:document"],
    );
    let stranger = actor(Uuid::now_v7(), MANAGER);
    assert_eq!(list(&manager).await, (200, json!(1)), "not the merged one");
    assert_eq!(list(&broker).await.0, 403);
    assert_eq!(list(&stranger).await, (200, json!(0)));
    for (who, contact, expected) in [
        (&broker, &ana, 403),
        (&stranger, &ana, 404),
        (&manager, &merged, 404),
    ] {
        let name = json!({ "name": contact.data().name });
        for (method, action) in [
            ("POST", "/exports"),
            ("GET", "/anonymize"),
            ("POST", "/anonymize"),
        ] {
            let uri = uri(contact, action);
            let (status, _) = send(&app, who, method, &uri, name.clone()).await;
            assert_eq!(status, expected, "{method} {action}");
        }
    }
    let name = json!({ "name": ana.data().name });
    let (status, refused) = send(&app, &manager, "POST", &uri(&ana, "/anonymize"), name).await;
    let code = &refused["error"]["code"];
    assert_eq!((status, code), (409, &json!("retention_period")));
}

#[sqlx::test(migrations = "./migrations")]
async fn one_request_never_holds_two_connections(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    shared_kernel::migrate(&pool).await.unwrap();
    let ana = insert_full(&pool, workspace_id).await;
    let single = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_with(pool.connect_options().as_ref().clone())
        .await
        .unwrap();
    let app = app(&single, Arc::new(InMemoryStorage::default())).await;
    let uri = |action: &str| format!("/contacts/{}{action}", ana.id());
    let name = json!({ "name": ana.data().name });
    for (method, uri, body, expected) in [
        ("DELETE", uri(""), json!({}), 200),
        ("GET", uri("/restoration"), json!({}), 200),
        ("POST", uri("/restoration"), json!({}), 204),
        ("DELETE", uri(""), json!({}), 200),
        ("GET", "/contacts/removed".to_string(), json!({}), 200),
        ("GET", uri("/anonymize"), json!({}), 200),
        ("POST", uri("/exports"), json!({}), 200),
        ("POST", uri("/anonymize"), name, 204),
    ] {
        let (status, answer) = send(&app, &manager, method, &uri, body).await;
        assert_eq!(status, expected, "{method} {uri} {answer}");
    }
}

async fn remove(app: &Router, who: &Actor, contact: &Contact) {
    let uri = format!("/contacts/{}", contact.id());
    let (status, answer) = send(app, who, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 200, "{answer}");
}

async fn restore(app: &Router, who: &Actor, contact: &Contact) -> (u16, Value) {
    let uri = format!("/contacts/{}/restoration", contact.id());
    send(app, who, "POST", &uri, json!({})).await
}

async fn bring(pool: &PgPool, contact: &Contact, owner: Uuid) {
    sqlx::query(
        "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $2 WHERE id = $1",
    )
    .bind(contact.id())
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn a_removed_customer_comes_back_whole_and_only_once(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    let deal = insert_deal(&pool, &[&ana]).await;
    sqlx::query(
        "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, due_on, \
         due_time, completed_at, deleted_at, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, $2, deal_id, $1, 'Ligar', due_on::date, '00:00', completed_at, deleted_at, now(), now() \
         FROM (VALUES (NULL::uuid, '2020-01-10', NULL::timestamptz, NULL::timestamptz), (NULL, '2999-01-10', NULL, NULL), \
         (NULL, $4, NULL, NULL), (NULL, '2020-01-10', now(), NULL), (NULL, '2020-01-10', NULL, now()), \
         ($3, '2020-01-10', NULL, NULL)) AS f (deal_id, due_on, completed_at, deleted_at)",
    )
    .bind(workspace_id)
    .bind(ana.id())
    .bind(deal.id())
    .bind(clock::business_date(clock::now()).to_string())
    .execute(&pool)
    .await
    .unwrap();
    // A customer with a deal is not removed.
    sqlx::query("UPDATE customers.deals SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let uri = format!("/contacts/{}", ana.id());
    let restoration = format!("{uri}/restoration");
    let (_, before) = send(&app, &manager, "GET", &uri, json!({})).await;
    assert_eq!(restore(&app, &manager, &ana).await.0, 404, "not removed");
    let (status, _) = send(&app, &manager, "GET", &restoration, json!({})).await;
    assert_eq!(status, 404, "not removed");
    remove(&app, &manager, &ana).await;
    let mut twin = full_contact_data();
    twin.document = None;
    twin.name = "Ana do mesmo número".into();
    let twin = Contact::new(workspace_id, twin, clock::now()).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &twin, None)
        .await
        .unwrap();
    let mut bia = full_contact_data();
    bia.document = None;
    bia.whatsapp = WhatsApp::parse("62911112222").unwrap();
    let bia = Contact::new(workspace_id, bia, clock::now()).unwrap();
    contacts::insert(&mut conn, &encryption(), &bia, None)
        .await
        .unwrap();
    drop(conn);

    let writer = actor(workspace_id, &["customer:read", "customer:write"]);
    let stranger = actor(Uuid::now_v7(), MANAGER);
    for (who, expected) in [(&writer, 403), (&stranger, 404)] {
        let (status, _) = send(&app, who, "GET", &restoration, json!({})).await;
        assert_eq!(status, expected);
        assert_eq!(restore(&app, who, &ana).await.0, expected);
    }
    let (status, preview) = send(&app, &manager, "GET", &restoration, json!({})).await;
    assert_eq!(status, 200, "{preview}");
    let same = json!([{ "id": twin.id(), "name": "Ana do mesmo número" }]);
    let expected = json!({ "follow_ups": 3, "late_follow_ups": 1, "same_whatsapp": same });
    assert_eq!(preview["data"], expected);

    let (one, other) = tokio::join!(restore(&app, &manager, &ana), restore(&app, &manager, &ana));
    let answers = [one.0, other.0];
    assert!(answers.contains(&204), "{answers:?}");
    assert!(
        answers.contains(&404) || answers.contains(&409),
        "{answers:?}"
    );
    assert_eq!(restore(&app, &manager, &ana).await.0, 404);

    let (status, mut after) = send(&app, &manager, "GET", &uri, json!({})).await;
    assert_eq!(status, 200, "{after}");
    let mut before = before;
    for contact in [&mut before, &mut after] {
        let data = contact["data"].as_object_mut().unwrap();
        data.remove("version");
        data.remove("updated_at");
    }
    assert_eq!(after, before);
    let (_, list) = send(&app, &manager, "GET", "/contacts/removed", json!({})).await;
    assert_eq!(list["meta"]["total"], 0);
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->'changes' ? 'restored'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audits.len(), 1, "{audits:?}");
    assert_eq!(audits[0]["changes"], json!({ "restored": true }));
    assert_eq!(audits[0]["actor_id"], json!(manager.user_id()));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_removed_customer_whose_data_was_erased_is_not_found_to_restore(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER);
    let ana = insert_full(&pool, workspace_id).await;
    remove(&app, &manager, &ana).await;
    let uri = |action: &str| format!("/contacts/{}/{action}", ana.id());
    let (status, _) = send(&app, &manager, "GET", &uri("restoration"), json!({})).await;
    assert_eq!(status, 200);

    let name = json!({ "name": ana.data().name });
    let (status, answer) = send(&app, &manager, "POST", &uri("anonymize"), name).await;
    assert_eq!(status, 204, "{answer}");
    let (status, _) = send(&app, &manager, "GET", &uri("restoration"), json!({})).await;
    assert_eq!(status, 404);
    assert_eq!(restore(&app, &manager, &ana).await.0, 404);
    let is_removed: bool =
        sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM customers.contacts")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(is_removed);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_customer_goes_back_to_the_same_broker_who_is_told_unless_they_left(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER).in_agency(Uuid::now_v7());
    let bia = broker(workspace_id);
    let member_id = bia.agency_member_id().unwrap();
    let ana = insert_full(&pool, workspace_id).await;
    bring(&pool, &ana, member_id).await;
    remove(&app, &bia, &ana).await;
    assert_eq!(restore(&app, &bia, &ana).await.0, 403);

    let (status, answer) = restore(&app, &manager, &ana).await;
    assert_eq!(status, 204, "{answer}");
    let uri = format!("/contacts/{}", ana.id());
    assert_eq!(send(&app, &bia, "GET", &uri, json!({})).await.0, 200);
    let told: Vec<(Uuid, String, Uuid)> =
        sqlx::query_as("SELECT member_id, kind, actor_member_id FROM customers.owner_notices")
            .fetch_all(&pool)
            .await
            .unwrap();
    let by = manager.agency_member_id().unwrap();
    assert_eq!(told, [(member_id, "contact_edited".to_string(), by)]);

    remove(&app, &bia, &ana).await;
    sqlx::query(
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(member_id)
    .bind(bia.user_id())
    .bind(by)
    .execute(&pool)
    .await
    .unwrap();
    let (status, answer) = restore(&app, &manager, &ana).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    assert_eq!(
        answer["error"]["message"],
        "Quem trouxe este cliente saiu da imobiliária. Não dá para restaurar."
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_open_erasure_also_a_retained_one_and_a_repeated_document_keep_it_removed(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER).in_agency(Uuid::now_v7());
    let bia = broker(workspace_id);
    let member_id = bia.agency_member_id().unwrap();
    let ana = insert_full(&pool, workspace_id).await;
    bring(&pool, &ana, member_id).await;
    remove(&app, &bia, &ana).await;
    let refused = async |message: &str| {
        let (status, answer) = restore(&app, &manager, &ana).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
        assert_eq!(answer["error"]["message"], message);
    };
    sqlx::query(
        "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
         requested_by_member_id, requested_by_user_id, reason, created_at, contest_until) \
         VALUES (gen_random_uuid(), $1, $2, 'contact', $3, $4, $5, 'Pediu', now(), current_date)",
    )
    .bind(workspace_id)
    .bind(ana.id())
    .bind(member_id)
    .bind(manager.agency_member_id())
    .bind(manager.user_id())
    .execute(&pool)
    .await
    .unwrap();
    let open = "Há um pedido aberto para apagar dados deste cliente. Espere o fim dele.";
    refused(open).await;
    for sql in [
        "UPDATE customers.erasure_requests SET retained_until = '2031-12-01'",
        "UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = now(), retained_until = NULL",
    ] {
        if sql.contains("cancelled") {
            refused(open).await;
        }
        sqlx::query(sql).execute(&pool).await.unwrap();
    }

    let twin = insert_full(&pool, workspace_id).await;
    bring(&pool, &twin, member_id).await;
    refused("Outro cadastro já tem o CPF ou CNPJ deste cliente.").await;
    let of_another = Uuid::now_v7();
    bring(&pool, &twin, of_another).await;
    let (status, answer) = restore(&app, &manager, &ana).await;
    assert_eq!(status, 204, "the same reach as on registering: {answer}");
}

/// The memberships it holds are the ones of who had the customer before.
#[sqlx::test(migrations = "./migrations")]
async fn a_customer_given_to_another_broker_while_the_restoration_waits_is_read_again(
    pool: PgPool,
) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let workspace_id = Uuid::now_v7();
    let manager = actor(workspace_id, MANAGER).in_agency(Uuid::now_v7());
    let bia = broker(workspace_id);
    let [from, to] = [&bia, &broker(workspace_id)].map(|one| one.agency_member_id().unwrap());
    let ana = insert_full(&pool, workspace_id).await;
    bring(&pool, &ana, from).await;
    remove(&app, &bia, &ana).await;

    let mut giving = pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE customers.contacts SET owner_member_id = $2, version = version + 1 WHERE id = $1",
    )
    .bind(ana.id())
    .bind(to)
    .execute(&mut *giving)
    .await
    .unwrap();
    let restoring = tokio::spawn({
        let (app, manager, ana) = (app.clone(), manager.clone(), ana.clone());
        async move { restore(&app, &manager, &ana).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!restoring.is_finished());
    giving.commit().await.unwrap();

    let (status, answer) = restoring.await.unwrap();
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );
    let told = "SELECT member_id FROM customers.owner_notices";
    let told = || sqlx::query_scalar::<_, Uuid>(told).fetch_all(&pool);
    assert!(told().await.unwrap().is_empty());
    assert_eq!(restore(&app, &manager, &ana).await.0, 204);
    assert_eq!(told().await.unwrap(), [to]);
}

/// Each one holds the customer, or the document, while the restoration waits, and is the first to end.
#[sqlx::test(migrations = "./migrations")]
async fn a_restoration_waits_for_what_came_first_and_answers_by_it(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    let hold = "SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = $2 FOR UPDATE";
    for (name, write, expected) in [
        (
            "anonymize",
            "UPDATE customers.contacts SET anonymized_at = now(), version = version + 1 WHERE workspace_id = $1 AND id = $2",
            (404, "not_found"),
        ),
        (
            "merge",
            "UPDATE customers.contacts SET version = version + 1, merged_into_id = \
             (SELECT id FROM customers.contacts WHERE workspace_id = $1 AND id <> $2) \
             WHERE workspace_id = $1 AND id = $2",
            (404, "not_found"),
        ),
        (
            "erasure request",
            "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
             requested_by_member_id, requested_by_user_id, reason, created_at, contest_until) \
             VALUES (gen_random_uuid(), $1, $2, 'contact', gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), \
             'Pediu', now(), current_date)",
            (409, "refused"),
        ),
        ("same document", "", (409, "refused")),
    ] {
        let workspace_id = Uuid::now_v7();
        let manager = actor(workspace_id, MANAGER);
        let ana = insert_full(&pool, workspace_id).await;
        insert_contact(&pool, workspace_id, "Bia Inventada").await;
        remove(&app, &manager, &ana).await;
        let mut first = pool.begin().await.unwrap();
        if write.is_empty() {
            let twin = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
            contacts::insert(&mut first, &encryption(), &twin, None)
                .await
                .unwrap();
        } else {
            for sql in [hold, write] {
                let write = sqlx::query(sql).bind(workspace_id).bind(ana.id());
                write.execute(&mut *first).await.unwrap();
            }
        }
        let restoring = tokio::spawn({
            let (app, manager, ana) = (app.clone(), manager.clone(), ana.clone());
            async move { restore(&app, &manager, &ana).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!restoring.is_finished(), "{name} is not waited for");
        first.commit().await.unwrap();
        let (status, answer) = restoring.await.unwrap();
        let code = answer["error"]["code"].as_str().unwrap();
        assert_eq!((status, code), expected, "{name} {answer}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn restoring_erasing_merging_and_registering_at_once_leave_one_answer(pool: PgPool) {
    let app = app(&pool, Arc::new(InMemoryStorage::default())).await;
    for round in 0..8 {
        let workspace_id = Uuid::now_v7();
        let manager = actor(workspace_id, MANAGER);
        let ana = insert_full(&pool, workspace_id).await;
        let kept = insert_contact(&pool, workspace_id, "Bia Inventada").await;
        remove(&app, &manager, &ana).await;
        let (uri, body) = match round % 4 {
            0 | 1 => (
                format!("/contacts/{}/anonymize", ana.id()),
                json!({ "name": ana.data().name }),
            ),
            2 => (
                format!("/contacts/{}/merge", kept.id()),
                json!({ "version": 1, "other_id": ana.id(), "other_version": 3 }),
            ),
            _ => (
                "/contacts".to_string(),
                json!({ "name": "Ana de novo", "whatsapp": "62900000009", "document_type": "cpf", "document": "52998224725" }),
            ),
        };
        let (restored, (status, answer)) = tokio::join!(
            restore(&app, &manager, &ana),
            send(&app, &manager, "POST", &uri, body)
        );
        let (is_live, is_erased, is_merged): (bool, bool, bool) = sqlx::query_as(
            "SELECT deleted_at IS NULL, anonymized_at IS NOT NULL, merged_into_id IS NOT NULL \
             FROM customers.contacts WHERE id = $1",
        )
        .bind(ana.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        match round % 4 {
            0 | 1 => {
                assert_eq!(status, 204, "{answer}");
                assert!(is_erased && !is_live);
                assert!([204, 404, 409].contains(&restored.0), "{}", restored.1);
            }
            2 => {
                assert_eq!(restored.0, 204, "{}", restored.1);
                assert_eq!(is_merged, status == 200, "{answer}");
                assert!(is_live != is_merged);
            }
            _ => {
                assert_eq!(is_live, restored.0 == 204, "{}", restored.1);
                assert!((status == 201) != is_live, "{status} {answer}");
            }
        }
    }
}
