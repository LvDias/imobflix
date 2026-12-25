use std::io::{Read, Write};
use std::net::TcpStream;

use axum::Extension;
use axum::body::Bytes;
use axum::routing::{self, put};
use futures_util::stream::pending;
use tokio::sync::{Notify, Semaphore};

use super::*;
use crate::uploads::{self, FILE_ROUTES};

const PHOTO: &str = "/api/profile/photo";
const CRECI_CARD: &str = "/api/profile/creci-card";
const STATEMENTS: &str = "/api/finance/books/{book_id}/statement-imports";
const DOCUMENTS: &str = "/api/contact-documents?kind=cpf";
pub(super) const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];

pub(super) async fn upload(
    router: &Router,
    session: &str,
    (method, uri): (&str, &str),
    bytes: Vec<u8>,
) -> (u16, Value, bool) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("sec-fetch-site", "same-origin")
        .header("x-file-name", "a.pdf")
        .header("cookie", session)
        .body(Body::from(bytes))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let says_when = response.headers().contains_key(header::RETRY_AFTER);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    (status, body["error"]["code"].clone(), says_when)
}

#[test]
fn every_route_that_takes_a_file_has_the_limits() {
    let doc = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    let mut taking_files = Vec::new();
    for (path, operations) in doc["paths"].as_object().unwrap() {
        for (method, operation) in operations.as_object().unwrap() {
            let content = &operation["requestBody"]["content"];
            let takes = |kind: &str| !content[kind].is_null();
            if takes("application/octet-stream") || takes("multipart/form-data") {
                taking_files.push((method.to_uppercase(), path.clone()));
            }
        }
    }
    let mut limited: Vec<(String, String)> = FILE_ROUTES
        .iter()
        .filter(|(_, path, _)| *path != uploads::STATEMENT_CONFIRMATION)
        .map(|(method, path, _)| (method.to_string(), path.to_string()))
        .collect();
    taking_files.sort();
    limited.sort();
    assert_eq!(taking_files, limited);
}

#[sqlx::test(migrations = false)]
async fn files_are_limited_per_person_and_per_account_before_they_are_read(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let limits = UploadLimits {
        per_person_per_day: 2,
        per_account_per_day: 3,
        ..UploadLimits::default()
    };
    let router = showing_the_active_account(limited_router(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        limits,
    ));
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "assistant").await;
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(ana.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let [ana, bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let too_large = || vec![0; 21 * 1024 * 1024];

    for _ in 0..4 {
        let refused = upload(&router, &bia, ("POST", DOCUMENTS), JPG.to_vec()).await;
        assert_eq!(refused, (403, json!("forbidden"), false));
    }
    for route in [("PUT", PHOTO), ("PUT", CRECI_CARD)] {
        let saved = upload(&router, &ana, route, JPG.to_vec()).await;
        assert_eq!(saved, (200, Value::Null, false), "{route:?}");
    }
    for route in [("PUT", PHOTO), ("PUT", CRECI_CARD), ("POST", DOCUMENTS)] {
        let refused = upload(&router, &ana, route, too_large()).await;
        assert_eq!(
            refused,
            (429, json!("daily_limit_reached"), true),
            "{route:?}"
        );
    }
    let saved = upload(&router, &bia, ("PUT", PHOTO), JPG.to_vec()).await;
    assert_eq!(saved.0, 200);
    let refused = upload(&router, &bia, ("PUT", PHOTO), too_large()).await;
    assert_eq!(refused, (429, json!("daily_limit_reached"), true));
    let removed = upload(&router, &ana, ("DELETE", PHOTO), Vec::new()).await;
    assert_eq!(removed.0, 200);
}

#[sqlx::test(migrations = false)]
async fn photos_of_properties_and_developments_share_a_limit_for_each_person(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let limits = UploadLimits {
        per_person_per_day: 1,
        per_account_per_day: 2,
        photos_per_person_per_hour: uploads::PHOTOS.len(),
        ..UploadLimits::default()
    };
    let router = showing_the_active_account(limited_router(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        limits,
    ));
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let property = super::properties::body();
    let (_, created) = call(&router, &ana, "POST", "/api/properties", property).await;
    let id = created["data"]["id"].as_str().unwrap();
    let send = async |route: &str| {
        let path = route.replace("{id}", id).replace("{floor_plan_id}", id);
        let uri = format!("{path}?action_id={}&batch_id={id}&place=1", Uuid::now_v7());
        upload(&router, &ana, ("POST", &uri), JPG.to_vec()).await
    };
    // The id is only of a property: what is not found counts all the same.
    for (route, status) in uploads::PHOTOS.iter().zip([201, 404, 404]) {
        assert_eq!(send(route).await.0, status, "{route}");
    }
    for route in uploads::PHOTOS {
        let refused = send(route).await;
        assert_eq!(refused, (429, json!("rate_limited"), true), "{route}");
    }
    let saved = upload(&router, &ana, ("PUT", PHOTO), JPG.to_vec()).await;
    assert_eq!(saved.0, 200);
}

#[sqlx::test(migrations = false)]
async fn files_sent_at_the_same_time_are_limited_until_each_one_ends(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let limiter = auth_context(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
    .rate_limiter();
    let limits = UploadLimits {
        at_once: 3,
        at_once_per_account: 2,
        at_once_per_person: 1,
        ..UploadLimits::default()
    };
    let entered = Arc::new(Notify::new());
    let finish = Arc::new(Semaphore::new(0));
    let handler = {
        let (entered, finish) = (entered.clone(), finish.clone());
        move || async move {
            entered.notify_one();
            let _permit = finish.acquire().await.unwrap();
        }
    };
    let app = uploads::limit(
        Router::new().route(PHOTO, put(handler)),
        limits,
        limiter,
        Arc::new(RoomyDisk),
    );
    let send = |(user_id, workspace_id): (Uuid, Uuid)| {
        let actor = Actor::new(user_id, workspace_id, Vec::new(), Channel::Web);
        let app = app.clone().layer(Extension(actor));
        let request = Request::put(PHOTO).body(Body::empty()).unwrap();
        async move { app.oneshot(request).await.unwrap() }
    };
    let assert_busy = async |sender| {
        let refused = send(sender).await;
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[header::RETRY_AFTER], "30");
    };
    let [office, second, third] = [(); 3].map(|()| Uuid::now_v7());
    let [ana, bia, caio, davi, eva] =
        [office, office, office, second, third].map(|workspace_id| (Uuid::now_v7(), workspace_id));

    let from_ana = tokio::spawn(send(ana));
    entered.notified().await;
    assert_busy(ana).await;
    let from_bia = tokio::spawn(send(bia));
    entered.notified().await;
    assert_busy(caio).await;
    let from_davi = tokio::spawn(send(davi));
    entered.notified().await;
    assert_busy(eva).await;

    from_ana.abort();
    assert!(from_ana.await.unwrap_err().is_cancelled());
    let from_caio = tokio::spawn(send(caio));
    entered.notified().await;

    finish.add_permits(1);
    assert_eq!(from_bia.await.unwrap().status(), StatusCode::OK);
    assert_eq!(from_caio.await.unwrap().status(), StatusCode::OK);
    assert_eq!(from_davi.await.unwrap().status(), StatusCode::OK);
    assert_eq!(send(ana).await.status(), StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn a_file_that_never_ends_gives_its_place_back_at_the_deadline(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let limiter = auth_context(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
    .rate_limiter();
    let limits = UploadLimits {
        at_once_per_person: 1,
        seconds: 1,
        ..UploadLimits::default()
    };
    let api = Router::new().route(PHOTO, put(async |_: Bytes| {}));
    let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), Vec::new(), Channel::Web);
    let app = uploads::limit(api, limits, limiter, Arc::new(RoomyDisk)).layer(Extension(actor));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = app.clone();
    let server = tokio::spawn(async { axum::serve(listener, service).await.unwrap() });

    let answer = tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        let patience = Some(Duration::from_secs(20));
        stream.set_read_timeout(patience).unwrap();
        let head =
            format!("PUT {PHOTO} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 9\r\n\r\nabc");
        stream.write_all(head.as_bytes()).unwrap();
        let mut status = [0; 12];
        stream.read_exact(&mut status).unwrap();
        (stream, status)
    });
    let (_still_open, status) = answer.await.unwrap();
    assert_eq!(&status, b"HTTP/1.1 422");

    let whole = Request::put(PHOTO).body(Body::from("abc")).unwrap();
    let saved = app.oneshot(whole).await.unwrap();
    assert_eq!(saved.status(), StatusCode::OK);
    server.abort();
}

#[sqlx::test(migrations = false)]
async fn a_statement_waits_for_its_place_with_the_other_files_and_does_not_count_in_the_day(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let limiter = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
    .rate_limiter();
    let limits = UploadLimits {
        per_person_per_day: 1,
        per_account_per_day: 2,
        at_once_per_person: 1,
        ..UploadLimits::default()
    };
    let api = Router::new()
        .route(STATEMENTS, routing::post(async |_: Bytes| {}))
        .route(PHOTO, put(async |_: Bytes| {}));
    let limited = uploads::limit(api, limits, limiter, Arc::new(RoomyDisk));
    let of_a_person = |permissions: Vec<String>| {
        let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), permissions, Channel::Web);
        limited.clone().layer(Extension(actor))
    };
    let ana = of_a_person(vec!["finance:access".into()]);
    let uri = STATEMENTS.replace("{book_id}", &Uuid::now_v7().to_string());
    let send = async |app: &Router, method: &str, uri: &str, body: Body| {
        let request = Request::builder().method(method).uri(uri);
        let request = request.body(body).unwrap();
        app.clone().oneshot(request).await.unwrap()
    };
    let without_end = || Body::from_stream(pending::<Result<Bytes, std::io::Error>>());

    let reading = tokio::spawn({
        let (ana, request) = (
            ana.clone(),
            Request::post(&uri).body(without_end()).unwrap(),
        );
        async move { ana.oneshot(request).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    for (method, uri) in [("POST", uri.as_str()), ("PUT", PHOTO)] {
        let refused = send(&ana, method, uri, without_end()).await;
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS, "{uri}");
        assert_eq!(refused.headers()[header::RETRY_AFTER], "30");
    }
    let forbidden = send(&of_a_person(Vec::new()), "POST", &uri, without_end()).await;
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    reading.abort();
    assert!(reading.await.unwrap_err().is_cancelled());
    for _ in 0..3 {
        let read = send(&ana, "POST", &uri, Body::from("abc")).await;
        assert_eq!(read.status(), StatusCode::OK);
    }
    assert_eq!(
        send(&ana, "PUT", PHOTO, Body::from("abc")).await.status(),
        StatusCode::OK
    );
}

/// With this percent free: a file would take from what is kept.
struct FullDisk(u64);

impl Disk for FullDisk {
    fn space(&self) -> Result<DiskSpace, UseCaseError> {
        Ok(DiskSpace {
            total_bytes: 100_000_000_000,
            free_bytes: 1_000_000_000 * self.0,
        })
    }
}

#[sqlx::test(migrations = false)]
async fn with_the_disk_almost_full_no_route_takes_a_file_and_a_form_without_one_goes_on(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let limiter = auth_context(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
    .rate_limiter();
    let mut api = Router::new();
    for (method, path, _) in FILE_ROUTES {
        let taken = async || StatusCode::OK;
        api = api.route(
            path,
            match method {
                "PUT" => put(taken),
                _ => routing::post(taken),
            },
        );
    }
    let permissions = FILE_ROUTES.iter().filter_map(|route| route.2);
    let permissions = permissions.map(String::from).collect();
    let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), permissions, Channel::Web);
    let limits = UploadLimits::default();
    let app = uploads::limit(api, limits, limiter, Arc::new(FullDisk(10))).layer(Extension(actor));
    let send = async |method: &str, path: &str, length: Option<&str>| {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(length) = length {
            request = request.header(header::CONTENT_LENGTH, length);
        }
        let request = request.body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        (status, body["error"]["code"].clone())
    };
    for (method, path, _) in FILE_ROUTES {
        // The photos answer for themselves, and the confirmation brings no file.
        let has_none = path.ends_with("/photos") || path == uploads::STATEMENT_CONFIRMATION;
        let expected = match has_none {
            true => (200, Value::Null),
            false => (409, json!("server_full")),
        };
        // Without its size, only what is free now is known.
        let expected_without_size = match path.contains("erasure-requests") {
            true => (200, Value::Null),
            false => expected.clone(),
        };
        assert_eq!(
            send(method, path, None).await,
            expected_without_size,
            "{path}"
        );
        assert_eq!(send(method, path, Some("16385")).await, expected, "{path}");
        let form = send(method, path, Some("16384")).await;
        assert_eq!(form, (200, Value::Null), "{path}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_api_checks_the_disk_before_a_file_and_does_not_count_the_refused_one(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let with_disk = |disk: Arc<dyn Disk>| {
        let auth = auth_context(
            pool.clone(),
            Arc::new(InMemoryEmailGateway::default()),
            Arc::new(InMemoryWhatsAppGateway::default()),
        );
        let customers = customers_context(&pool, &auth);
        let space = PhotoSpace { disk, ..roomy() };
        let limits = UploadLimits {
            per_person_per_day: 1,
            ..UploadLimits::default()
        };
        showing_the_active_account(http::router(
            pool.clone(),
            auth,
            customers,
            assistant_on(),
            space,
            limits,
            BodyLimits::default(),
        ))
    };
    let full = with_disk(Arc::new(FullDisk(19)));
    let ana = Person::ana(&pool).await.sign_in(&full).await;
    for route in [("PUT", PHOTO), ("POST", DOCUMENTS)] {
        let refused = upload(&full, &ana, route, JPG.to_vec()).await;
        assert_eq!(refused, (409, json!("server_full"), false), "{route:?}");
    }
    let roomy = with_disk(Arc::new(RoomyDisk));
    let saved = upload(&roomy, &ana, ("PUT", PHOTO), JPG.to_vec()).await;
    assert_eq!(saved.0, 200);
}

#[sqlx::test(migrations = false)]
async fn with_15_percent_free_only_the_file_of_a_request_to_erase_enters(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let limiter = auth_context(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
    .rate_limiter();
    async fn taken(_: Bytes) {}
    let [documents, request, attachment] = [
        "/api/contact-documents",
        "/api/contacts/{id}/erasure-requests",
        "/api/erasure-requests/{id}/attachment",
    ];
    let api = Router::new()
        .route(documents, routing::post(taken))
        .route(request, routing::post(taken))
        .route(attachment, routing::post(taken));
    let permissions = ["customer:document", "customer:manage"].map(String::from);
    let actor = Actor::new(
        Uuid::now_v7(),
        Uuid::now_v7(),
        permissions.to_vec(),
        Channel::Web,
    );
    let limits = UploadLimits::default();
    let app = uploads::limit(api, limits, limiter, Arc::new(FullDisk(15))).layer(Extension(actor));
    for (path, expected) in [(documents, 409), (request, 200), (attachment, 200)] {
        let file = vec![0; 100_000];
        let request = Request::post(path)
            .header(header::CONTENT_LENGTH, file.len())
            .body(Body::from(file))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status().as_u16(), expected, "{path}");
    }
}
