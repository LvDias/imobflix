use auth::TermsOutdated;
use axum::Router;
use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::UseCaseError;

use crate::channel_routes::{self, OpenRoutes};

pub const OPEN: OpenRoutes = &[
    ("GET", "/api/terms"),
    ("GET", "/api/me/terms-acceptances"),
    ("POST", "/api/me/terms-acceptances"),
    ("GET", "/api/me"),
    ("GET", "/api/me/security-events"),
    ("GET", "/api/me/data-copy"),
    ("POST", "/api/me/data-copy"),
    ("GET", "/api/sessions"),
    ("DELETE", "/api/sessions"),
    ("DELETE", "/api/sessions/{id}"),
    ("POST", "/api/sessions/refresh"),
    ("POST", "/api/sign-out"),
    ("PUT", "/api/password"),
    ("GET", "/api/two-factor"),
    ("POST", "/api/two-factor"),
    ("POST", "/api/two-factor/confirm"),
    ("POST", "/api/two-factor/disable"),
    ("PUT", "/api/contact-changes/email"),
    ("PUT", "/api/contact-changes/phone"),
    ("POST", "/api/contact-changes/{channel}/codes"),
    ("POST", "/api/contact-changes/{channel}/confirm"),
    ("GET", "/api/marketing-consent"),
    ("PUT", "/api/marketing-consent"),
    // Their own conversations. Asking stays closed in `AuthContext::assistant_actor`.
    ("GET", "/api/assistant/conversations"),
    ("GET", "/api/assistant/conversations/{id}"),
    ("DELETE", "/api/assistant/conversations/{id}"),
];

/// What a customer asked for goes on being answered by the only person who can. Nothing else of the account.
pub const OPEN_TO_ANSWER: OpenRoutes = &[
    ("GET", "/api/me/requests-to-answer"),
    ("POST", "/api/erasure-requests/{id}/contest"),
    ("POST", "/api/departures/{id}/requests/{request_id}/answer"),
    // Contesting is in the active account, and the person may have another one.
    ("PUT", "/api/active-workspace"),
];

pub const WITHOUT_SIGNING_IN: OpenRoutes = &[
    ("GET", "/api/health"),
    ("GET", "/api/openapi.json"),
    ("POST", "/api/sign-in"),
    ("POST", "/api/sign-in/second-step"),
    ("GET", "/api/sign-ups"),
    ("POST", "/api/sign-ups"),
    ("GET", "/api/sign-ups/current"),
    ("PUT", "/api/sign-ups/current/phone"),
    ("POST", "/api/sign-ups/current/{channel}/codes"),
    ("POST", "/api/sign-ups/current/{channel}/confirm"),
    ("POST", "/api/password-recoveries"),
    ("POST", "/api/password-resets"),
    ("GET", "/api/opened-invitation"),
    ("POST", "/api/opened-invitation"),
    ("DELETE", "/api/opened-invitation"),
    ("POST", "/api/public/lead-forms/{key}/leads"),
    ("GET", "/api/public/sites/{address}"),
    ("GET", "/api/public/sites/{address}/listings"),
    ("GET", "/api/public/sites/{address}/listings/{code}"),
    ("GET", "/api/public/sites/{address}/resolution"),
    ("GET", "/api/public/sites/{address}/sitemap"),
    ("POST", "/api/public/sites/{address}/leads"),
    ("GET", "/api/public/site-photos/{public_key}/{width}"),
    ("GET", "/api/public/site-portraits/{portrait_key}/{width}"),
];

pub fn close(api: Router) -> Router {
    api.layer(middleware::from_fn(refuse_outdated_terms))
}

async fn refuse_outdated_terms(request: Request, next: Next) -> Result<Response, UseCaseError> {
    let is_closed = [OPEN, OPEN_TO_ANSWER, WITHOUT_SIGNING_IN]
        .iter()
        .all(|open| !channel_routes::is_open(&request, open));
    if is_closed && request.extensions().get::<TermsOutdated>().is_some() {
        return Err(UseCaseError::TermsOutdated);
    }
    Ok(next.run(request).await)
}
