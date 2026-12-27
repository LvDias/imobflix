use auth::CreciReviewAccounts;
use axum::http::HeaderMap;

use super::*;

const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// The whole API as it goes out, with the terms already in force for everybody.
fn with_the_review(pool: &PgPool, accounts: Option<CreciReviewAccounts>) -> Router {
    let config = AuthConfig {
        terms: TermsSchedule::parse(terms::IN_FORCE).unwrap(),
        creci_review: accounts,
        ..auth_config()
    };
    let auth = AuthContext::new(
        pool.clone(),
        config,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        Arc::new(InMemoryStorage::default()),
    );
    router_with_limits(
        pool.clone(),
        auth,
        UploadLimits::default(),
        BodyLimits::default(),
    )
}

pub(super) async fn ask(
    router: &Router,
    cookies: &str,
    site: &str,
    method: &str,
    uri: &str,
    body: &str,
) -> (u16, HeaderMap, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, cookies)
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", site)
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap().to_vec();
    (parts.status.as_u16(), parts.headers, body)
}

#[tokio::test]
async fn turned_off_the_contract_says_nothing_of_the_area() {
    let router = with_the_review(&unreachable_pool(), None);
    let mut expected = contract();
    let paths = expected["paths"].as_object_mut().unwrap();
    paths.retain(|path, _| !path.starts_with("/api/platform"));
    let schemas = expected["components"]["schemas"].as_object_mut().unwrap();
    let of_the_team = serde_json::to_value(auth::TeamApiDoc::openapi()).unwrap();
    let of_the_team = of_the_team["components"]["schemas"].as_object().unwrap();
    let shared = ["ErrorBody", "ErrorDetail", "PageMeta"];
    schemas.retain(|name, _| shared.contains(&name.as_str()) || !of_the_team.contains_key(name));

    let (status, _, body) = ask(&router, "", "same-origin", "GET", "/api/openapi.json", "").await;

    assert_eq!(status, 200);
    // Not `assert_eq`, which would print the whole of it twice.
    assert!(serde_json::from_slice::<Value>(&body).unwrap() == expected);
}

#[sqlx::test(migrations = false)]
async fn for_everybody_else_the_area_of_the_team_is_an_unknown_address(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let on = with_the_review(&pool, Some(CreciReviewAccounts::All));
    let off = with_the_review(&pool, None);
    let owner = Person::ana(&pool).await.sign_in(&on).await;
    let (_, me) = get_as(&on, &owner, "/api/me").await;
    assert_eq!(me["data"]["pending_terms"]["outdated"], true);

    assert_unknown(&[
        (&on, "", "signed out"),
        (&on, owner.as_str(), "an owner with new terms"),
        (&off, owner.as_str(), "turned off"),
    ])
    .await;
}

/// With nothing else to stop them: no new terms, and the account of the screen in each request.
#[sqlx::test(migrations = false)]
async fn neither_an_administrator_nor_who_was_removed_from_the_team_sees_the_area(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [_, bia, caio]) = customer_ownership::agency(&pool).await;
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE user_id = $1")
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let administrator = bia.sign_in(&router).await;
    let removed = enter_the_team(&pool, &router, &caio).await;
    let list = "/api/platform/creci-checks?list=waiting";
    assert_eq!(get_as(&router, &removed, list).await.0, StatusCode::OK);
    sqlx::query("UPDATE auth.platform_members SET removed_at = now()")
        .execute(&pool)
        .await
        .unwrap();

    assert_unknown(&[
        (&router, administrator.as_str(), "an administrator"),
        (&router, removed.as_str(), "removed from the team"),
    ])
    .await;
    app.close().await;
}

/// Every address of the area answers these people as one that does not exist, whatever they send.
async fn assert_unknown(people: &[(&Router, &str, &str)]) {
    let mut paths: Vec<String> = contract()["paths"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|path| path.starts_with("/api/platform"))
        .map(|path| assistant_locks::with_ids(path))
        .collect();
    assert_eq!(paths.len(), 10);
    paths.extend(["/api/platform", "/api/platform/", "/api/platform/nope"].map(String::from));
    let too_big = "a".repeat(300 * 1024);
    let mut wrong = Vec::new();
    for &(router, cookies, who) in people {
        for (site, body) in [
            ("same-origin", "{}"),
            ("same-origin", "not json"),
            ("same-origin", too_big.as_str()),
            ("cross-site", "{}"),
        ] {
            for method in METHODS {
                let unknown = ask(router, cookies, site, method, "/api/nope", body).await;
                assert_eq!(unknown.0, 404);
                for path in &paths {
                    let answer = ask(router, cookies, site, method, path, body).await;
                    if answer != unknown {
                        let (status, headers, _) = answer;
                        wrong.push(format!("{who} {site} {method} {path} {status} {headers:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// By the API, in a new session with the password and a code.
pub(super) async fn enter_the_team(pool: &PgPool, router: &Router, person: &Person) -> String {
    let session = person.sign_in(router).await;
    let password = json!({ "current_password": PASSWORD });
    let (_, setup) = send(router, "POST", "/api/two-factor", &session, password).await;
    let code = json!({ "code": person_record::totp(setup["data"]["secret"].as_str().unwrap()) });
    let (_, on) = send(router, "POST", "/api/two-factor/confirm", &session, code).await;
    // As `platform-team.sql` does it, which is not of the role of the API.
    sqlx::query(
        "INSERT INTO auth.platform_members SELECT gen_random_uuid(), user_id, id, now(), NULL \
         FROM auth.two_factors WHERE user_id = $1",
    )
    .bind(person.user_id)
    .execute(pool)
    .await
    .unwrap();
    let code = &on["data"]["recovery_codes"][0];
    let entry = json!({ "password": PASSWORD, "code": code });
    let (_, entered) = send(router, "POST", "/api/platform/entries", &session, entry).await;
    assert!(entered["data"]["entered_until"].is_string(), "{entered}");
    session
}
