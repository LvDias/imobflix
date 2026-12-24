mod options;
mod property;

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
        property::ApiDoc::openapi()
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    property::router(context).layer(middleware::from_fn(hide_from_agencies))
}

async fn hide_from_agencies(request: Request, next: Next) -> Result<Response, UseCaseError> {
    let actor = request.extensions().get::<Actor>();
    if actor.is_some_and(|actor| actor.agency_member_id().is_some()) {
        return Err(UseCaseError::NotFound("property"));
    }
    Ok(next.run(request).await)
}
