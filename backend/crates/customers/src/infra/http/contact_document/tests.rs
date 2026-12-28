use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, InMemoryStorage};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::fakes::{InMemoryLimits, InMemoryMemberDirectory};
use crate::context::CustomersContext;
use crate::enterprise::value_objects::{DocumentKind, MAX_FILE_BYTES};
use crate::test_support::{actor, encryption, insert_contact, insert_deal};

const BROKER: &[&str] = &["customer:read", "customer:write", "customer:document"];
const ASSISTANT: &[&str] = &["customer:read", "customer:write"];
const PDF: &[u8] = b"%PDF-1.7 inventado";

async fn send_half(app: &Router, who: &Actor, uri: &str) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = app.clone().layer(Extension(who.clone()));
    let server = tokio::spawn(async { axum::serve(listener, service).await.unwrap() });
    let head = format!(
        "POST {uri} HTTP/1.1\r\nHost: localhost\r\nX-File-Name: a.pdf\r\nContent-Length: 1000\r\n\r\n%PDF-1.7"
    );
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(head.as_bytes()).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        stream.read_to_end(&mut Vec::new()).unwrap();
    })
    .await
    .unwrap();
    server.abort();
}

async fn app(pool: &PgPool) -> Router {
    shared_kernel::migrate(pool).await.unwrap();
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
        proposals_enabled: false,
        rent_funnel_enabled: false,
        owner_notice_retention: None,
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(InMemoryMemberDirectory::default()),
        limits: Arc::new(InMemoryLimits::default()),
        storage: Arc::new(InMemoryStorage::default()),
        deal_stopped_after_days: 7,
    })
}

async fn send(
    app: &Router,
    who: &Actor,
    method: &str,
    uri: &str,
    file_name: Option<&str>,
    body: impl Into<Body>,
) -> (u16, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(file_name) = file_name {
        request = request.header("X-File-Name", file_name);
    }
    let response = app
        .clone()
        .layer(Extension(who.clone()))
        .oneshot(request.body(body.into()).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[sqlx::test(migrations = "./migrations")]
async fn a_file_is_sent_listed_opened_and_removed(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);
    let contact = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&contact]).await;
    let (contact_id, deal_id) = (contact.id(), deal.id());
    let upload = format!(
        "/contact-documents?kind=proof_of_income&contact_id={contact_id}&deal_id={deal_id}"
    );
    let name = Some("renda%20%2B%20inven%C3%A7%C3%A3o%20%26%20cia.pdf");

    let (status, sent) = send(&app, &broker, "POST", &upload, name, PDF).await;

    assert_eq!(status, 201, "{sent}");
    let id = sent["data"]["id"].as_str().unwrap();
    assert_eq!(
        sent["data"],
        json!({
            "id": id,
            "contact_id": contact_id,
            "deal_id": deal_id,
            "kind": "proof_of_income",
            "file_name": "renda + invenção & cia.pdf",
            "content_type": "application/pdf",
            "size_bytes": PDF.len(),
            "created_at": sent["data"]["created_at"],
        })
    );
    let of_contact = format!("/contact-documents?contact_id={contact_id}");
    let of_deal = format!("/contact-documents?deal_id={deal_id}");
    for uri in [&of_contact, &of_deal] {
        let listed = send(&app, &broker, "GET", uri, None, "").await;
        assert_eq!(listed, (200, json!({ "data": [sent["data"]] })));
    }
    let uri = format!("/contact-documents/{id}");
    let (status, opened) = send(&app, &broker, "POST", &format!("{uri}/reveals"), None, "").await;
    assert_eq!(status, 200);
    let url = opened["data"]["url"].as_str().unwrap();
    assert!(url.contains(id) && !url.contains("renda"), "{url}");

    assert_eq!(send(&app, &broker, "DELETE", &uri, None, "").await.0, 200);
    let listed = send(&app, &broker, "GET", &of_contact, None, "").await;
    assert_eq!(listed, (200, json!({ "data": [] })));
    assert_eq!(send(&app, &broker, "DELETE", &uri, None, "").await.0, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_preview_is_the_file_itself_which_the_browser_never_opens_as_a_page(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);
    let contact = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let upload = format!(
        "/contact-documents?kind=identity&contact_id={}",
        contact.id()
    );
    let photo = [&[0xFF, 0xD8, 0xFF, 0xE0], "<script>rg</script>".as_bytes()].concat();
    for (file, content_type) in [(PDF.to_vec(), "application/pdf"), (photo, "image/jpeg")] {
        let name = Some("rg-da-ana.html");
        let (_, sent) = send(&app, &broker, "POST", &upload, name, file.clone()).await;
        let id = sent["data"]["id"].as_str().unwrap();
        let request = Request::post(format!("/contact-documents/{id}/previews"));
        let response = app
            .clone()
            .layer(Extension(broker.clone()))
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), 200);
        let headers = [
            "content-type",
            "content-length",
            "content-disposition",
            "x-content-type-options",
            "cache-control",
        ]
        .map(|name| response.headers()[name].to_str().unwrap().to_string());
        let size = file.len().to_string();
        assert_eq!(
            headers,
            [content_type, &size, "attachment", "nosniff", "no-store"]
        );
        assert!(!format!("{:?}", response.headers()).contains("ana"));
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(body, file);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn files_need_the_permission_and_stay_in_their_workspace(pool: PgPool) {
    let app = app(&pool).await;
    let ana = actor(Uuid::now_v7(), BROKER);
    let assistant = actor(ana.workspace_id(), ASSISTANT);
    let bia = actor(Uuid::now_v7(), BROKER);
    let contact = insert_contact(&pool, ana.workspace_id(), "Ana Inventada").await;
    let owner = format!("contact_id={}", contact.id());
    let upload = format!("/contact-documents?kind=identity&{owner}");
    let name = Some("rg.pdf");
    let (_, sent) = send(&app, &ana, "POST", &upload, name, PDF).await;
    let id = sent["data"]["id"].as_str().unwrap();

    for (method, uri, foreign) in [
        ("GET", format!("/contact-documents?{owner}"), 200),
        ("POST", upload.clone(), 404),
        ("POST", format!("/contact-documents/{id}/reveals"), 404),
        ("POST", format!("/contact-documents/{id}/previews"), 404),
        ("DELETE", format!("/contact-documents/{id}"), 404),
    ] {
        let (status, _) = send(&app, &assistant, method, &uri, name, PDF).await;
        assert_eq!(status, 403, "{method} {uri}");
        let (status, body) = send(&app, &bia, method, &uri, name, PDF).await;
        assert_eq!(status, foreign, "{method} {uri}");
        if foreign == 200 {
            assert_eq!(body, json!({ "data": [] }));
        }
    }
    let too_large = vec![0; MAX_FILE_BYTES + 1];
    let (unread, _) = send(&app, &assistant, "POST", &upload, name, too_large).await;
    assert_eq!(unread, 403);
    let uri = format!("/contact-documents?{owner}");
    let (_, listed) = send(&app, &ana, "GET", &uri, None, "").await;
    assert_eq!(listed["data"][0]["id"], id);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refusal_names_the_field_and_an_interrupted_upload_saves_nothing(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);
    let contact = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    let list = format!("/contact-documents?contact_id={}", contact.id());
    let upload = format!("{list}&kind=cpf");
    let mut largest = PDF.to_vec();
    largest.resize(MAX_FILE_BYTES, 0);
    let mut too_large = largest.clone();
    too_large.push(0);
    let name = Some("cpf.pdf");

    for (uri, name, body, field) in [
        (upload.as_str(), name, b"<html>".to_vec(), "file"),
        (&upload, name, too_large, "file"),
        (&upload, None, PDF.to_vec(), "file_name"),
        (&upload, Some("%20"), PDF.to_vec(), "file_name"),
        (
            "/contact-documents?kind=cpf",
            name,
            PDF.to_vec(),
            "contact_id",
        ),
    ] {
        let (status, refused) = send(&app, &broker, "POST", uri, name, body).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    for uri in [
        "/contact-documents",
        &format!("{list}&deal_id={}", Uuid::now_v7()),
    ] {
        let (status, _) = send(&app, &broker, "GET", uri, None, "").await;
        assert_eq!(status, 422);
    }
    send_half(&app, &broker, &upload).await;
    let listed = send(&app, &broker, "GET", &list, None, "").await;
    assert_eq!(listed, (200, json!({ "data": [] })));

    let (status, _) = send(&app, &broker, "POST", &upload, name, largest).await;
    assert_eq!(status, 201);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_database_accepts_every_kind(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);
    let contact = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
    for kind in DocumentKind::ALL {
        let kind = kind.as_str();
        let uri = format!("/contact-documents?kind={kind}&contact_id={}", contact.id());
        let (status, sent) = send(&app, &broker, "POST", &uri, Some("a.pdf"), PDF).await;
        assert_eq!((status, &sent["data"]["kind"]), (201, &json!(kind)));
    }
}
