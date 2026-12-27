use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request as HttpRequest, header};
use axum::routing::get;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::FakePlatformAccess;
use crate::application::repositories::traits::UserRepository;
use crate::enterprise::value_objects::Device;
use crate::infra::database::PostgresUserRepository;
use crate::infra::http::session_cookies::session_cookies;
use crate::test_support::{context, insert_user};

const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// Without an account: somebody of the team may have none.
async fn signed_in(pool: &PgPool) -> String {
    let user_id = insert_user(pool, "ana@example.com", "62900000001").await;
    let user = PostgresUserRepository::new(pool.clone())
        .find_by_id(user_id)
        .await
        .unwrap()
        .unwrap();
    let context = context(pool.clone());
    let now = shared_kernel::clock::now();
    let started = context.session_starter();
    let started = started.start(&user, Device::default(), now).await.unwrap();
    let keys = &context.config.access_token_keys;
    let response = session_cookies(keys, &started.session, None, now).into_response();
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    cookie.split(';').next().unwrap().to_string()
}

fn api(mut context: AuthContext, access: FakePlatformAccess) -> Router {
    context.platform_access = Arc::new(access);
    let probe = only(get(async || "seen"));
    let area = Router::new().route("/probe", probe).fallback(no_route);
    Router::new()
        .nest("/platform", for_the_team(area, &context))
        .fallback(no_route)
}

async fn ask(
    api: &Router,
    cookie: &str,
    site: &str,
    method: &str,
    uri: &str,
) -> (u16, HeaderMap, Vec<u8>) {
    let request = HttpRequest::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, cookie)
        .header("sec-fetch-site", site)
        .body(Body::from("not json"))
        .unwrap();
    let response = api.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap().to_vec();
    (parts.status.as_u16(), parts.headers, body)
}

#[sqlx::test(migrations = "./migrations")]
async fn for_who_is_not_of_the_team_the_area_answers_as_an_unknown_address(pool: PgPool) {
    let cookie = signed_in(&pool).await;
    let outsider = api(context(pool.clone()), FakePlatformAccess::Outsider);
    let of_the_team = api(context(pool.clone()), FakePlatformAccess::Entered);
    let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], Channel::Assistant);
    let by_the_chat = of_the_team.clone().layer(Extension(actor));

    assert_hidden(&outsider, &cookie, "outsider").await;
    assert_hidden(&of_the_team, "", "signed out").await;
    assert_hidden(&by_the_chat, &cookie, "another channel").await;
    pool.close().await;
    assert_hidden(&of_the_team, &cookie, "database down").await;
}

async fn assert_hidden(api: &Router, cookie: &str, who: &str) {
    for site in ["same-origin", "cross-site"] {
        for method in METHODS {
            let unknown = ask(api, cookie, site, method, "/nope").await;
            assert_eq!(unknown.0, 404);
            for uri in ["/platform/probe", "/platform/nope", "/platform"] {
                let answer = ask(api, cookie, site, method, uri).await;
                assert_eq!(answer, unknown, "{who} {site} {method} {uri}");
            }
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn who_is_of_the_team_reaches_the_routes_and_no_answer_lists_the_methods(pool: PgPool) {
    let cookie = signed_in(&pool).await;
    let api = api(context(pool), FakePlatformAccess::NotEntered);

    let (status, _, body) = ask(&api, &cookie, "same-origin", "GET", "/platform/probe").await;
    assert_eq!((status, body.as_slice()), (200, &b"seen"[..]));
    // A write from another site is refused before anybody knows who it is.
    for (site, method) in [("same-origin", "POST"), ("cross-site", "DELETE")] {
        let (status, headers, _) = ask(&api, &cookie, site, method, "/platform/probe").await;
        assert_eq!(status, 404);
        assert!(!headers.contains_key(header::ALLOW), "{headers:?}");
    }
}
