pub mod client_ip;
pub mod cookies;

use axum::{Router, middleware};
use utoipa::OpenApi;

use crate::context::AuthContext;

#[derive(OpenApi)]
#[openapi()]
pub struct ApiDoc;

pub fn router(context: AuthContext) -> Router {
    Router::new().layer(middleware::from_fn_with_state(
        context,
        client_ip::resolve_client_ip,
    ))
}
