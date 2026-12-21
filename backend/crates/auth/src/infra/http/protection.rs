use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, Channel, UseCaseError, clock};

use crate::application::repositories::traits::{MembershipRepository, SessionRepository};
use crate::context::AuthContext;
use crate::infra::crypto::AccessTokenKeys;
use crate::infra::database::{PostgresMembershipRepository, PostgresSessionRepository};
use crate::infra::http::cookies::read_cookie;
use crate::infra::http::session_cookies::ACCESS_COOKIE;

const PROVIDER_WEBHOOK: &str = "/webhooks/evolution";
const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

#[derive(Clone)]
struct Authentication {
    keys: AccessTokenKeys,
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

pub fn protect(router: Router, context: &AuthContext) -> Router {
    let authentication = Authentication {
        keys: context.config.access_token_keys.clone(),
        session_repository: Arc::new(PostgresSessionRepository::new(context.pool.clone())),
        membership_repository: Arc::new(PostgresMembershipRepository::new(context.pool.clone())),
    };
    router
        .layer(middleware::from_fn_with_state(authentication, authenticate))
        .layer(middleware::from_fn(refuse_cross_site_writes))
}

async fn authenticate(
    State(authentication): State<Authentication>,
    mut request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let now = clock::now();
    let user = read_cookie(request.headers(), ACCESS_COOKIE)
        .and_then(|token| authentication.keys.read(token, now));
    if let Some(user) = user
        && authentication
            .session_repository
            .is_active(user.user_id, user.session_id, now)
            .await?
    {
        let member = authentication
            .membership_repository
            .find_by_user_id(user.user_id)
            .await?;
        let extensions = request.extensions_mut();
        extensions.insert(user);
        extensions.remove::<Actor>();
        if let Some(member) = member {
            extensions.insert(member.actor(Channel::Web));
        }
    }
    Ok(next.run(request).await)
}

async fn refuse_cross_site_writes(request: Request, next: Next) -> Result<Response, UseCaseError> {
    if request.method().is_safe()
        || request.uri().path() == PROVIDER_WEBHOOK
        || is_same_origin(request.headers())
    {
        return Ok(next.run(request).await);
    }
    Err(UseCaseError::Forbidden)
}

fn is_same_origin(headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get(SEC_FETCH_SITE) {
        return site == "same-origin";
    }
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let origin = text(header::ORIGIN).and_then(|origin| {
        origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"))
    });
    match (origin, text(header::HOST)) {
        (Some(origin), Some(host)) => origin.eq_ignore_ascii_case(host),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn only_writes_from_the_same_origin_are_accepted() {
        for (sec_fetch_site, origin, accepted) in [
            (Some("same-origin"), None, true),
            (Some("same-origin"), Some("https://app.example"), true),
            (Some("same-site"), Some("https://app.example"), false),
            (Some("cross-site"), Some("https://app.example"), false),
            (Some("none"), None, false),
            (None, Some("https://app.example"), true),
            (None, Some("http://APP.example"), true),
            (None, Some("https://evil.example"), false),
            (None, Some("https://app.example.evil.example"), false),
            (None, Some("https://app.example:8443"), false),
            (None, Some("null"), false),
            (None, None, false),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, HeaderValue::from_static("app.example"));
            if let Some(value) = sec_fetch_site {
                headers.insert(SEC_FETCH_SITE, HeaderValue::from_static(value));
            }
            if let Some(value) = origin {
                headers.insert(header::ORIGIN, HeaderValue::from_static(value));
            }
            assert_eq!(
                is_same_origin(&headers),
                accepted,
                "{sec_fetch_site:?} {origin:?}"
            );
        }
    }
}
