use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, Method, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, ActorRefusal, Channel, UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::SessionRepository;
use crate::application::usecases::terms::TermsCheck;
use crate::context::AuthContext;
use crate::enterprise::entities::ActiveAccount;
use crate::infra::crypto::AccessTokenKeys;
use crate::infra::database::PostgresSessionRepository;
use crate::infra::http::cookies::read_cookie;
use crate::infra::http::session_cookies::ACCESS_COOKIE;

const PROVIDER_WEBHOOK: &str = "/webhooks/evolution";
const SHOWN_WORKSPACE: HeaderName = HeaderName::from_static("x-workspace-id");
const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

#[derive(Clone, Copy)]
pub struct TermsOutdated;

#[derive(Clone)]
struct Authentication {
    keys: AccessTokenKeys,
    session_repository: Arc<dyn SessionRepository>,
    terms: TermsCheck,
}

pub fn protect(router: Router, context: &AuthContext) -> Router {
    let authentication = Authentication {
        keys: context.config.access_token_keys.clone(),
        session_repository: Arc::new(PostgresSessionRepository::new(context.pool.clone())),
        terms: context.terms_check(),
    };
    router
        .layer(middleware::from_fn_with_state(authentication, authenticate))
        .layer(middleware::from_fn_with_state(
            Arc::<str>::from(context.config.web_url.as_str()),
            refuse_cross_site_writes,
        ))
}

async fn authenticate(
    State(authentication): State<Authentication>,
    mut request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let acts_in_another_channel = request
        .extensions()
        .get::<Actor>()
        .is_some_and(|actor| actor.channel() != Channel::Web);
    if acts_in_another_channel {
        return Err(UseCaseError::Forbidden);
    }
    let now = clock::now();
    let user = read_cookie(request.headers(), ACCESS_COOKIE)
        .and_then(|token| authentication.keys.read(token, now));
    if let Some(user) = user
        && let Some(account) = authentication
            .session_repository
            .active_account(&user, now)
            .await?
    {
        if authentication.terms.is_outdated(user.user_id).await? {
            request.extensions_mut().insert(TermsOutdated);
        }
        let is_read = request.method().is_safe();
        let refusal = match &account {
            ActiveAccount::Chosen(member) => {
                shown_account_refusal(request.headers(), is_read, member.workspace_id())
            }
            // First whether the tab shows this account: one that shows another is told to load again.
            ActiveAccount::Suspended(member) => {
                shown_account_refusal(request.headers(), is_read, member.workspace_id())
                    .or(Some(ActorRefusal::AccountSuspended))
            }
            ActiveAccount::ChoiceRequired => Some(ActorRefusal::WorkspaceChoiceRequired),
            ActiveAccount::Missing => None,
        };
        let extensions = request.extensions_mut();
        extensions.insert(user);
        extensions.remove::<Actor>();
        // The refusal wins over the actor of a suspended account, which only says to GET /me which one is active.
        if let ActiveAccount::Chosen(member) | ActiveAccount::Suspended(member) = account {
            extensions.insert(member.actor(Channel::Web));
        }
        if let Some(refusal) = refusal {
            extensions.insert(refusal);
        }
    }
    Ok(next.run(request).await)
}

fn shown_account_refusal(
    headers: &HeaderMap,
    is_read: bool,
    active_id: Uuid,
) -> Option<ActorRefusal> {
    if !headers.contains_key(SHOWN_WORKSPACE) {
        return (!is_read).then_some(ActorRefusal::PageOutdated);
    }
    headers
        .get_all(SHOWN_WORKSPACE)
        .iter()
        .any(|shown| shown.to_str().ok().and_then(|shown| shown.parse().ok()) != Some(active_id))
        .then_some(ActorRefusal::WorkspaceChanged)
}

async fn refuse_cross_site_writes(
    State(web_url): State<Arc<str>>,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    if request.method().is_safe()
        || request.uri().path() == PROVIDER_WEBHOOK
        || is_site_form(request.method(), request.uri().path())
        || is_same_origin(request.headers(), &web_url)
    {
        return Ok(next.run(request).await);
    }
    Err(UseCaseError::Forbidden)
}

fn is_site_form(method: &Method, path: &str) -> bool {
    method == Method::POST
        && path
            .strip_prefix("/public/lead-forms/")
            .and_then(|rest| rest.strip_suffix("/leads"))
            .is_some_and(|key| !key.is_empty() && !key.contains('/'))
}

fn is_same_origin(headers: &HeaderMap, web_url: &str) -> bool {
    if let Some(site) = headers.get(SEC_FETCH_SITE) {
        return site == "same-origin";
    }
    headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok())
        .is_some_and(|origin| origin.eq_ignore_ascii_case(web_url))
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn only_the_route_of_the_site_forms_accepts_writes_from_another_site() {
        assert!(is_site_form(&Method::POST, "/public/lead-forms/k/leads"));
        for (method, path) in [
            (Method::DELETE, "/public/lead-forms/k/leads"),
            (Method::PATCH, "/public/lead-forms/k/leads"),
            (Method::POST, "/public/lead-forms//leads"),
            (Method::POST, "/public/lead-forms/leads"),
            (Method::POST, "/public/lead-forms/k/leads/"),
            (Method::POST, "/public/lead-forms/k/../../deals/leads"),
            (Method::POST, "/lead-forms/k/leads"),
            (Method::POST, "/lead-forms"),
        ] {
            assert!(!is_site_form(&method, path), "{method} {path}");
        }
    }

    #[test]
    fn only_writes_from_the_same_origin_are_accepted() {
        for (sec_fetch_site, origin, accepted) in [
            (Some("same-origin"), None, true),
            (Some("same-origin"), Some("https://app.example"), true),
            (Some("same-site"), Some("https://app.example"), false),
            (Some("cross-site"), Some("https://app.example"), false),
            (Some("none"), None, false),
            (None, Some("https://app.example"), true),
            (None, Some("https://APP.example"), true),
            (None, Some("http://app.example"), false),
            (None, Some("https://evil.example"), false),
            (None, Some("https://app.example.evil.example"), false),
            (None, Some("https://app.example:8443"), false),
            (None, Some("null"), false),
            (None, None, false),
        ] {
            let mut headers = HeaderMap::new();
            if let Some(value) = sec_fetch_site {
                headers.insert(SEC_FETCH_SITE, HeaderValue::from_static(value));
            }
            if let Some(value) = origin {
                headers.insert(header::ORIGIN, HeaderValue::from_static(value));
            }
            assert_eq!(
                is_same_origin(&headers, "https://app.example"),
                accepted,
                "{sec_fetch_site:?} {origin:?}"
            );
        }
    }
}
