mod options;
mod owner;
mod property;
mod registry_number;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, UseCaseError};
use utoipa::OpenApi;

use crate::context::PropertiesContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        let mut doc = property::ApiDoc::openapi();
        doc.merge(owner::ApiDoc::openapi());
        doc.merge(registry_number::ApiDoc::openapi());
        doc
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    let routes = property::router(context)
        .merge(owner::router(context))
        .merge(registry_number::router(context));
    routes.layer(middleware::from_fn(hide_from_agencies))
}

async fn hide_from_agencies(
    actor: Actor,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    if actor.agency_member_id().is_some() {
        return Err(UseCaseError::NotFound("property"));
    }
    Ok(next.run(request).await)
}
