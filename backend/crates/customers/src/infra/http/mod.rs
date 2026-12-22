mod options;
mod stage;

use axum::Router;
use utoipa::OpenApi;

use crate::context::CustomersContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        stage::ApiDoc::openapi()
    }
}

pub fn router(context: &CustomersContext) -> Router {
    Router::new().merge(stage::router(context))
}
