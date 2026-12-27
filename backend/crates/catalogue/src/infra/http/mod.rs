mod desk;
mod finding;
mod notices;
mod options;
mod participation;
mod people;
mod request;
#[cfg(test)]
mod tests;

use axum::Router;
use shared_kernel::{Actor, UseCaseError};
use utoipa::OpenApi;

use crate::application::door::not_found;
use crate::context::CatalogueContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        participation::ApiDoc::openapi()
            .merge_from(desk::ApiDoc::openapi())
            .merge_from(finding::ApiDoc::openapi())
            .merge_from(request::ApiDoc::openapi())
            .merge_from(notices::ApiDoc::openapi())
    }
}

pub fn router(context: &CatalogueContext) -> Router {
    Router::new()
        .merge(participation::router(context))
        .merge(desk::router(context))
        .merge(finding::router(context))
        .merge(request::router(context))
        .merge(notices::router(context))
}

/// The answer of a reading that was not written yet: the one of who does not take part.
fn closed<T>() -> Result<T, UseCaseError> {
    Err(not_found())
}

/// The same for a change, which another channel never makes.
fn closed_to<T>(actor: &Actor) -> Result<T, UseCaseError> {
    actor.require_change()?;
    Err(not_found())
}
