use axum::http::{HeaderName, header};
use axum::response::AppendHeaders;
use shared_kernel::{SignedInUser, UseCaseError};
use time::{Duration, OffsetDateTime};

use crate::enterprise::entities::Session;
use crate::infra::crypto::{ACCESS_TOKEN_LIFETIME, AccessTokenKeys};
use crate::infra::http::cookies::set_cookie;

pub const ACCESS_COOKIE: &str = "access";
pub const REFRESH_COOKIE: &str = "refresh";

pub type SetCookies = AppendHeaders<Vec<(HeaderName, axum::http::HeaderValue)>>;

pub fn session_cookies(
    keys: &AccessTokenKeys,
    session: &Session,
    refresh_token: Option<&str>,
    now: OffsetDateTime,
) -> Result<SetCookies, UseCaseError> {
    let user = SignedInUser {
        user_id: session.user_id(),
        session_id: session.id(),
    };
    let mut cookies = vec![(
        header::SET_COOKIE,
        set_cookie(
            ACCESS_COOKIE,
            &keys.issue(user, now)?,
            ACCESS_TOKEN_LIFETIME,
        )?,
    )];
    if let Some(refresh_token) = refresh_token {
        cookies.push((
            header::SET_COOKIE,
            set_cookie(REFRESH_COOKIE, refresh_token, Session::IDLE_LIFETIME)?,
        ));
    }
    Ok(AppendHeaders(cookies))
}

pub fn clear_session_cookies() -> Result<SetCookies, UseCaseError> {
    Ok(AppendHeaders(vec![
        (
            header::SET_COOKIE,
            set_cookie(ACCESS_COOKIE, "", Duration::ZERO)?,
        ),
        (
            header::SET_COOKIE,
            set_cookie(REFRESH_COOKIE, "", Duration::ZERO)?,
        ),
    ]))
}
