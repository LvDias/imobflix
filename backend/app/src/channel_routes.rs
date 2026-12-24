use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, Channel, UseCaseError};

pub type OpenRoutes = &'static [(&'static str, &'static str)];

pub const OPEN: OpenRoutes = &[
    ("GET", "/api/contacts"),
    ("GET", "/api/contacts/{id}"),
    ("GET", "/api/contacts/{id}/timeline"),
    ("GET", "/api/deals"),
    ("GET", "/api/deals/{id}"),
    ("GET", "/api/follow-ups"),
    ("GET", "/api/stages"),
    ("GET", "/api/finance/books"),
    ("GET", "/api/finance/books/{book_id}/budgets"),
    ("GET", "/api/finance/books/{book_id}/cash-flow"),
    ("GET", "/api/finance/books/{book_id}/entries"),
    ("GET", "/api/finance/books/{book_id}/summary"),
    ("GET", "/api/finance/charge-notices"),
];

pub fn close(api: Router, open: OpenRoutes) -> Router {
    api.layer(middleware::from_fn_with_state(open, refuse_other_channels))
}

async fn refuse_other_channels(
    State(open): State<OpenRoutes>,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let from_the_web = request
        .extensions()
        .get::<Actor>()
        .is_none_or(|actor| actor.channel() == Channel::Web);
    if !from_the_web && !is_open(&request, open) {
        return Err(UseCaseError::Forbidden);
    }
    Ok(next.run(request).await)
}

pub fn is_open(request: &Request, open: OpenRoutes) -> bool {
    request
        .extensions()
        .get::<MatchedPath>()
        .is_some_and(|path| open.contains(&(request.method().as_str(), path.as_str())))
}
