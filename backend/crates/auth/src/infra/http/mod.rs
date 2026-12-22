pub mod client_ip;
pub mod cookies;
mod evolution_webhook;
mod protection;
mod session;
pub mod session_cookies;

use axum::{Router, middleware};
use utoipa::OpenApi;

use crate::context::AuthContext;

pub use protection::protect;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        session::ApiDoc::openapi()
    }
}

pub fn router(context: AuthContext) -> Router {
    Router::new()
        .merge(evolution_webhook::router(&context))
        .merge(session::router(&context))
        .layer(middleware::from_fn_with_state(
            context,
            client_ip::resolve_client_ip,
        ))
}
