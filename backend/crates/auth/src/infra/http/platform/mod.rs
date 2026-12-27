//! The area of our team. For anybody else it does not exist: everything under it answers what an unknown
//! address answers, in the status, the body and the headers.

mod cases;
#[cfg(test)]
mod cases_tests;
mod entry;
#[cfg(test)]
mod entry_tests;

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, any};
use shared_kernel::{Actor, Channel, SignedInUser, UseCaseError};
use utoipa::OpenApi;

use crate::application::ports::PlatformAccess;
use crate::context::AuthContext;
use crate::infra::http::protect;

/// Without the prefix `/platform`, which only the documents have: the API nests the area in it.
pub fn platform_router(context: &AuthContext) -> Router {
    let entered = middleware::from_fn_with_state(context.platform_access.clone(), only_who_entered);
    Router::new()
        .merge(entry::router(context))
        .merge(cases::router(context).route_layer(entered))
        .fallback(no_route)
}

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        entry::ApiDoc::openapi().merge_from(cases::ApiDoc::openapi())
    }
}

/// Put in the answer by the gate, and never sent.
#[derive(Clone, Copy)]
struct InTheTeam;

/// The gate goes around everything of the area, the terms included, and `hide` around the gate: whatever
/// refuses somebody who did not pass it, a write from another site or the database that is down, is the same 404.
pub fn for_the_team(area: Router, context: &AuthContext) -> Router {
    let gate = middleware::from_fn_with_state(context.platform_access.clone(), only_the_team);
    protect(area.layer(gate), context).layer(middleware::from_fn(hide))
}

async fn only_the_team(
    State(access): State<Arc<dyn PlatformAccess>>,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let extensions = request.extensions();
    let is_from_the_web = extensions
        .get::<Actor>()
        .is_none_or(|actor| actor.channel() == Channel::Web);
    let user = extensions.get::<SignedInUser>().copied();
    let user = user
        .filter(|_| is_from_the_web)
        .ok_or(UseCaseError::NotFound("route"))?;
    if !access.is_member(&user).await? {
        return Err(UseCaseError::NotFound("route"));
    }
    let mut response = next.run(request).await;
    response.extensions_mut().insert(InTheTeam);
    Ok(response)
}

/// Password and code. Here and not in each use case, where one could forget it.
async fn only_who_entered(
    State(access): State<Arc<dyn PlatformAccess>>,
    user: SignedInUser,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    access.require(&user).await?;
    Ok(next.run(request).await)
}

async fn hide(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    match response.extensions().get::<InTheTeam>() {
        Some(InTheTeam) => response,
        None => UseCaseError::NotFound("route").into_response(),
    }
}

async fn no_route() -> UseCaseError {
    UseCaseError::NotFound("route")
}

/// Every route of the area goes through here. axum writes `Allow` in the answer to a wrong method outside every
/// layer, where `hide` does not reach: only the handler of `any` turns it off, `fallback` alone does not.
fn only<S: Clone + Send + Sync + 'static>(methods: MethodRouter<S>) -> MethodRouter<S> {
    methods.merge(any(no_route))
}

#[cfg(test)]
mod tests;
