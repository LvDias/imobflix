use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Instant;

use axum::Extension;
use axum::body::Bytes;
use axum::routing::post;
use futures_util::stream::pending;
use shared_kernel::ClientIp;
use tokio::sync::Semaphore;

use super::*;
use crate::bodies::{self, AtOnce};

const SMALL: usize = 16 * 1024;

fn at_once(total: usize, per_address: usize) -> AtOnce {
    AtOnce { total, per_address }
}

fn limits() -> BodyLimits {
    BodyLimits {
        small: at_once(2, 1),
        large: at_once(2, 1),
        seconds: 1,
    }
}

fn from_address(router: &Router, last: u8) -> Router {
    let address = ClientIp::Address([203, 0, 113, last].into());
    router.clone().layer(Extension(address))
}

fn body_of(length: usize) -> Request<Body> {
    Request::post("/")
        .header(header::CONTENT_LENGTH, length)
        .body(Body::from(vec![b' '; length]))
        .unwrap()
}

fn without_end(length: Option<usize>) -> Request<Body> {
    let request = Request::post("/");
    let request = match length {
        Some(length) => request.header(header::CONTENT_LENGTH, length),
        None => request.header(header::TRANSFER_ENCODING, "chunked"),
    };
    let body = Body::from_stream(pending::<Result<Bytes, std::io::Error>>());
    request.body(body).unwrap()
}

async fn answer(router: &Router, request: Request<Body>) -> (u16, Option<String>) {
    let response = router.clone().oneshot(request).await.unwrap();
    let retry_after = response.headers().get(header::RETRY_AFTER);
    let retry_after = retry_after.map(|value| value.to_str().unwrap().to_owned());
    (response.status().as_u16(), retry_after)
}

async fn started(
    router: &Router,
    request: Request<Body>,
) -> tokio::task::JoinHandle<(u16, Option<String>)> {
    let router = router.clone();
    let started = tokio::spawn(async move { answer(&router, request).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    started
}

/// Sends the head, then one piece at a time until the answer comes.
fn slowly(address: SocketAddr, framing: &str, piece: Option<&'static [u8]>) -> (String, Duration) {
    let mut stream = TcpStream::connect(address).unwrap();
    let pace = Some(Duration::from_millis(200));
    stream.set_read_timeout(pace).unwrap();
    let start = Instant::now();
    let head = format!(
        "POST /api/sign-in HTTP/1.1\r\nHost: localhost\r\nSec-Fetch-Site: same-origin\r\n\
         Content-Type: application/json\r\n{framing}\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = [0; 2048];
    while start.elapsed() < Duration::from_secs(15) {
        match stream.read(&mut answer) {
            Ok(length) => {
                let answer = String::from_utf8_lossy(&answer[..length]).into_owned();
                return (answer, start.elapsed());
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => panic!("{error}"),
        }
        if let Some(piece) = piece {
            stream.write_all(piece).unwrap();
        }
    }
    panic!("no answer to {framing}");
}

#[sqlx::test(migrations = false)]
async fn a_body_has_one_deadline_from_its_start_to_its_end(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let router = router_with_limits(pool, auth, UploadLimits::default(), limits());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    let server = tokio::spawn(async move { axum::serve(listener, service).await });

    // One place of each size, so each case also proves that the one before gave its place back.
    for (framing, piece) in [
        ("Content-Length: 90", None),
        ("Content-Length: 90", Some(b" ".as_slice())),
        ("Content-Length: 90000", None),
        ("Content-Length: 90000", Some(b" ")),
        ("Transfer-Encoding: chunked", None),
        ("Transfer-Encoding: chunked", Some(b"1\r\n \r\n")),
    ] {
        let sending = tokio::task::spawn_blocking(move || slowly(address, framing, piece));
        let (answer, took) = sending.await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 408"), "{framing}: {answer}");
        assert!(answer.contains("body_too_slow"), "{framing}: {answer}");
        let second = Duration::from_secs(1);
        assert!(took >= second && took < 5 * second, "{framing}: {took:?}");
    }
    server.abort();
}

#[tokio::test]
async fn small_and_large_bodies_have_limits_apart_per_address_and_in_all() {
    let read = Router::new().route("/", post(async |_: Bytes| {}));
    let limits = BodyLimits {
        seconds: 60,
        ..limits()
    };
    let is_ok = (200, None);
    let wait = Some("30".to_owned());
    for (full, other) in [(SMALL, SMALL + 1), (SMALL + 1, SMALL)] {
        let router = bodies::limit(read.clone(), limits);
        let [ana, bia, caio] = [1, 2, 3].map(|last| from_address(&router, last));

        let from_ana = started(&ana, without_end(Some(full))).await;
        assert_eq!(answer(&ana, body_of(full)).await, (429, wait.clone()));
        assert_eq!(answer(&ana, body_of(other)).await, is_ok);
        assert_eq!(answer(&bia, body_of(full)).await, is_ok);

        let from_bia = started(&bia, without_end(Some(full))).await;
        assert_eq!(answer(&caio, body_of(full)).await, (503, wait.clone()));
        assert_eq!(answer(&caio, body_of(other)).await, is_ok);

        for sending in [from_ana, from_bia] {
            sending.abort();
            assert!(sending.await.unwrap_err().is_cancelled());
        }
        for router in [&ana, &bia, &caio] {
            assert_eq!(answer(router, body_of(full)).await, is_ok);
        }
    }
}

#[tokio::test]
async fn a_body_that_does_not_say_its_size_counts_as_large() {
    let read = Router::new().route("/", post(async |_: Bytes| {}));
    let limits = BodyLimits {
        seconds: 60,
        ..limits()
    };
    let router = from_address(&bodies::limit(read, limits), 1);
    let sending = started(&router, without_end(None)).await;
    let wait = Some("30".to_owned());
    assert_eq!(answer(&router, body_of(SMALL + 1)).await, (429, wait));
    assert_eq!(answer(&router, body_of(SMALL)).await, (200, None));
    sending.abort();
}

#[tokio::test]
async fn an_address_with_200_small_bodies_waits_and_another_one_does_not() {
    let read = Router::new().route("/", post(async |_: Bytes| {}));
    let router = bodies::limit(read, BodyLimits::default());
    let [ana, bia] = [1, 2].map(|last| from_address(&router, last));
    let sending: Vec<_> = (0..200)
        .map(|_| {
            let ana = ana.clone();
            tokio::spawn(async move { answer(&ana, without_end(Some(SMALL))).await })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let wait = Some("30".to_owned());
    assert_eq!(answer(&ana, body_of(1)).await, (429, wait));
    assert_eq!(answer(&bia, body_of(1)).await, (200, None));
    for sending in sending {
        sending.abort();
    }
}

#[tokio::test]
async fn the_place_is_given_back_when_the_body_arrived_and_not_with_the_answer() {
    let finish = Arc::new(Semaphore::new(0));
    let handler = {
        let finish = finish.clone();
        async move |_: Bytes| {
            let _permit = finish.acquire().await.unwrap();
        }
    };
    let router = bodies::limit(Router::new().route("/", post(handler)), limits());
    let router = from_address(&router, 1);

    let first = started(&router, body_of(SMALL + 1)).await;
    let second = started(&router, body_of(SMALL + 1)).await;
    assert!(!first.is_finished() && !second.is_finished());
    // Past the deadline of the body, which no longer counts.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    finish.add_permits(2);
    assert_eq!(first.await.unwrap(), (200, None));
    assert_eq!(second.await.unwrap(), (200, None));
}

#[sqlx::test(migrations = false)]
async fn every_route_that_takes_a_body_has_the_limits(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router(pool.clone())).await;
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let closed = BodyLimits {
        small: at_once(0, 1),
        large: at_once(0, 1),
        ..BodyLimits::default()
    };
    let (_, customers) = super::assistant_locks::contexts(&pool);
    let router = http::router(
        pool.clone(),
        auth,
        customers,
        super::sites::configured(&pool, [ana.workspace_id]),
        roomy(),
        UploadLimits::default(),
        closed,
    );
    // Of our team, and entered, so that only what this test looks at can refuse her in that area.
    let of_the_team = "WITH setup AS (INSERT INTO auth.two_factors (id, user_id, encrypted_secret, created_at, enabled_at, \
                       last_used_step) VALUES (gen_random_uuid(), $1, 'x', now(), now(), 0) RETURNING id), \
                       team AS (INSERT INTO auth.platform_members SELECT gen_random_uuid(), $1, id, now(), NULL FROM setup) \
                       INSERT INTO auth.platform_entries VALUES (gen_random_uuid(), $1, $2, now(), now() + interval '4 hours')";
    let of_the_session = super::assistant_locks::session_of(&pool, ana.user_id).await;
    sqlx::query(of_the_team)
        .bind(ana.user_id)
        .bind(of_the_session.session_id)
        .execute(&pool)
        .await
        .unwrap();
    let doc = contract();
    let photo = format!("?action_id={0}&batch_id={0}&place=1", Uuid::now_v7());
    let authorization = format!("?action_id={}", Uuid::now_v7());
    let mut others = Vec::new();
    let mut checked = 0;
    for (path, operations) in doc["paths"].as_object().unwrap() {
        // Not written yet, so they read nothing. It fails here when part B2 is in, and then they are 503 as the others.
        let expected = match path.starts_with("/api/platform/creci-checks") {
            true => 404,
            false => 503,
        };
        for (method, operation) in operations.as_object().unwrap() {
            let Some(content) = operation["requestBody"]["content"].as_object() else {
                continue;
            };
            let kind = content.keys().next().unwrap();
            let uri = super::assistant_locks::with_ids(path);
            let query = match path.as_str() {
                "/api/contact-documents" => "?kind=cpf",
                "/api/properties/{id}/photos"
                | "/api/developments/{id}/photos"
                | "/api/developments/{id}/floor-plans/{floor_plan_id}/photos" => &photo,
                "/api/properties/{id}/documents" => "?kind=registry_record",
                "/api/properties/{id}/authorizations" | "/api/properties/{id}/rentals" => {
                    &authorization
                }
                "/api/properties/{id}/authorizations/{authorization_id}/file" => "?version=1",
                "/api/properties/{id}/rentals/{rental_id}/files" => "?kind=contract",
                _ => "",
            };
            let request = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(uri + query)
                .header("content-type", format!("{kind}; boundary=x"))
                .header("sec-fetch-site", "same-origin")
                .header("x-file-name", "a.pdf")
                .header("x-workspace-id", ana.workspace_id.to_string())
                .header("cookie", &session)
                .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
                .body(Body::from("{}"))
                .unwrap();
            let (status, _) = answer(&router, request).await;
            checked += 1;
            if status != expected {
                others.push(format!("{status} {method} {path}"));
            }
        }
    }
    assert!(checked > 100);
    assert_eq!(others, Vec::<String>::new());
}

#[sqlx::test(migrations = false)]
async fn each_address_has_places_of_its_own(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let limits = BodyLimits {
        large: at_once(400, 1),
        ..BodyLimits::default()
    };
    let router = router_with_limits(pool, auth, UploadLimits::default(), limits);
    let sign_in = |last: u8, body: Body| {
        Request::post("/api/sign-in")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .extension(ConnectInfo(SocketAddr::from(([203, 0, 113, last], 443))))
            .body(body)
            .unwrap()
    };
    let without_end = Body::from_stream(pending::<Result<Bytes, std::io::Error>>());

    let sending = started(&router, sign_in(1, without_end)).await;
    let wait = Some("30".to_owned());
    let of_another = answer(&router, sign_in(2, Body::from("{}"))).await;
    assert_eq!(of_another, (422, None));
    let of_the_same = answer(&router, sign_in(1, Body::from("{}"))).await;
    assert_eq!(of_the_same, (429, wait));
    sending.abort();
}

#[sqlx::test(migrations = false)]
async fn the_site_of_a_form_can_read_a_refusal_and_another_site_cannot(pool: PgPool) {
    const SITE: &str = "https://www.exemplo.com.br";
    migrate(&pool).await.unwrap();
    let open = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&open).await;
    let form = super::site_forms::create_form(&open, &ana).await;
    let uri = |key: &str| format!("/api/public/lead-forms/{key}/leads");
    let known = uri(form["key"].as_str().unwrap());
    let unknown = uri(&Uuid::now_v7().to_string());
    let short = BodyLimits {
        seconds: 1,
        ..BodyLimits::default()
    };
    let no_large = BodyLimits {
        large: at_once(0, 1),
        ..BodyLimits::default()
    };
    let none_per_address = BodyLimits {
        large: at_once(400, 0),
        ..BodyLimits::default()
    };
    for (limits, expected) in [(short, 408), (none_per_address, 429), (no_large, 503)] {
        let auth = auth_context(
            pool.clone(),
            Arc::new(InMemoryEmailGateway::default()),
            Arc::new(InMemoryWhatsAppGateway::default()),
        );
        let router = router_with_limits(pool.clone(), auth, UploadLimits::default(), limits);
        for (uri, origin, allowed) in [
            (&known, SITE, true),
            (&known, "https://outro.example", false),
            (&unknown, SITE, false),
        ] {
            let request = Request::post(uri)
                .header("content-type", "application/json")
                .header("sec-fetch-site", "cross-site")
                .header("origin", origin)
                .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
                .body(Body::from_stream(pending::<Result<Bytes, std::io::Error>>()))
                .unwrap();
            let refused = router.clone().oneshot(request).await.unwrap();
            assert_eq!(refused.status(), expected, "{origin}");
            let headers = refused.headers();
            let reader = headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN);
            assert_eq!(
                reader.map(|value| value.to_str().unwrap()),
                allowed.then_some(SITE)
            );
            assert_eq!(headers.contains_key(header::VARY), allowed);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_refusal_that_does_not_need_the_body_comes_before_its_limits(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let closed = BodyLimits {
        small: at_once(0, 1),
        large: at_once(0, 1),
        ..BodyLimits::default()
    };
    let router = router_with_limits(pool, auth, UploadLimits::default(), closed);
    let (status, body) = call(&router, "", "POST", "/api/contacts", json!({})).await;
    assert_eq!(status, 401, "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_body_has_256_kb_and_the_lines_of_a_statement_have_2_mb(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let send = async |uri: &str, body: Value, length: usize| {
        let mut body = body.to_string();
        body.push_str(&" ".repeat(length - body.len()));
        let request = Request::post(uri)
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .header("cookie", &ana)
            .body(Body::from(body))
            .unwrap();
        answer(&router, request).await.0
    };
    let limit = 256 * 1024;
    let label = |name: &str| json!({ "name": name, "color": "blue" });
    let labels = "/api/labels";
    let fits = send(labels, label("Praia"), limit).await;
    let passes = send(labels, label("Campo"), limit + 1).await;
    assert_eq!((fits, passes), (201, 422));

    let id = Uuid::now_v7();
    let lines = format!("/api/finance/books/{id}/statement-imports/{id}/confirmation");
    let limit = 2 * 1024 * 1024;
    let fits = send(&lines, json!({ "lines": [] }), limit).await;
    let passes = send(&lines, json!({ "lines": [] }), limit + 1).await;
    assert_eq!((fits, passes), (404, 422));
}
