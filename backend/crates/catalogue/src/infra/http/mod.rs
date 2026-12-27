mod desk;
mod finding;
mod notices;
mod options;
mod participation;
mod people;
pub(super) mod request;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use utoipa::OpenApi;

use crate::application::door::CatalogueDoor;
use crate::context::CatalogueContext;
use crate::infra::database::{PostgresBlockRepository, PostgresParticipantRepository};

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

/// What every route passes first, but for the participation.
pub(super) fn door(context: &CatalogueContext) -> CatalogueDoor {
    CatalogueDoor::new(
        Arc::new(context.switches.clone()),
        context.ports.brokers.clone(),
        Arc::new(PostgresBlockRepository::new(context.pool.clone())),
        Arc::new(PostgresParticipantRepository::new(context.pool.clone())),
    )
}
