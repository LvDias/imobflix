use axum::Extension;
use axum::routing::put;
use tokio::sync::{Notify, Semaphore};

use super::*;
use crate::uploads;

const PHOTO: &str = "/api/profile/photo";
const CRECI_CARD: &str = "/api/profile/creci-card";
const DOCUMENTS: &str = "/api/contact-documents?kind=cpf";
const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];

async fn upload(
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
            if !operation["requestBody"]["content"]["application/octet-stream"].is_null() {
                taking_files.push((method.to_uppercase(), path.clone()));
            }
        }
    }
    let with_own_limit = ("POST", "/api/finance/books/{book_id}/statement-imports");
    let mut limited: Vec<(String, String)> = uploads::FILE_ROUTES
        .iter()
        .map(|(method, path, _)| (*method, *path))
        .chain([with_own_limit])
        .map(|(method, path)| (method.to_string(), path.to_string()))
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
async fn files_sent_at_the_same_time_are_limited_until_each_one_ends(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let limiter = auth_context(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
    .rate_limiter();
    let limits = UploadLimits {
        at_once: 2,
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
    let app = uploads::limit(Router::new().route(PHOTO, put(handler)), limits, limiter);
    let send = |user_id: Uuid| {
        let actor = Actor::new(user_id, Uuid::now_v7(), Vec::new(), Channel::Web);
        let app = app.clone().layer(Extension(actor));
        let request = Request::put(PHOTO).body(Body::empty()).unwrap();
        async move { app.oneshot(request).await.unwrap() }
    };
    let assert_busy = async |user_id| {
        let refused = send(user_id).await;
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[header::RETRY_AFTER], "30");
    };
    let [ana, bia, caio] = [(); 3].map(|()| Uuid::now_v7());

    let from_ana = tokio::spawn(send(ana));
    entered.notified().await;
    assert_busy(ana).await;
    let from_bia = tokio::spawn(send(bia));
    entered.notified().await;
    assert_busy(caio).await;

    from_ana.abort();
    assert!(from_ana.await.unwrap_err().is_cancelled());
    let from_caio = tokio::spawn(send(caio));
    entered.notified().await;

    finish.add_permits(1);
    assert_eq!(from_bia.await.unwrap().status(), StatusCode::OK);
    assert_eq!(from_caio.await.unwrap().status(), StatusCode::OK);
    assert_eq!(send(ana).await.status(), StatusCode::OK);
}
