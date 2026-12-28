mod account_export;
mod agency_rule;
pub mod client_ip;
mod contact_change;
pub mod cookies;
mod evolution_webhook;
pub mod invitation;
pub mod member;
mod morning_email;
mod own_data;
mod password;
mod person_event;
mod platform;
mod profile;
mod protection;
mod push_device;
mod session;
pub mod session_cookies;
mod sign_up;
mod terms;
mod two_factor;
pub mod workspace;

use axum::{Router, middleware};
use shared_kernel::UseCaseError;
use tracing::Instrument;
use tracing::instrument::WithSubscriber;
use utoipa::OpenApi;

use crate::context::AuthContext;

pub use platform::{ApiDoc as TeamApiDoc, for_the_team, platform_router};
pub use protection::{TermsOutdated, protect};

async fn finish_even_if_disconnected<T: Send + 'static>(
    work: impl Future<Output = Result<T, UseCaseError>> + Send + 'static,
) -> Result<T, UseCaseError> {
    tokio::spawn(work.in_current_span().with_current_subscriber())
        .await
        .map_err(|_| UseCaseError::Internal("request task stopped".into()))?
}

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        session::ApiDoc::openapi()
            .merge_from(sign_up::ApiDoc::openapi())
            .merge_from(workspace::ApiDoc::openapi())
            .merge_from(member::ApiDoc::openapi())
            .merge_from(invitation::ApiDoc::openapi())
            .merge_from(password::ApiDoc::openapi())
            .merge_from(own_data::ApiDoc::openapi())
            .merge_from(account_export::ApiDoc::openapi())
            .merge_from(morning_email::ApiDoc::openapi())
            .merge_from(profile::ApiDoc::openapi())
            .merge_from(contact_change::ApiDoc::openapi())
            .merge_from(two_factor::ApiDoc::openapi())
            .merge_from(person_event::ApiDoc::openapi())
            .merge_from(agency_rule::ApiDoc::openapi())
            .merge_from(terms::ApiDoc::openapi())
            .merge_from(push_device::ApiDoc::openapi())
    }
}

pub fn router(context: AuthContext) -> Router {
    Router::new()
        .merge(evolution_webhook::router(&context))
        .merge(session::router(&context))
        .merge(sign_up::router(&context))
        .merge(workspace::router(&context))
        .merge(member::router(&context))
        .merge(invitation::router(&context))
        .merge(password::router(&context))
        .merge(own_data::router(&context))
        .merge(account_export::router(&context))
        .merge(morning_email::router(&context))
        .merge(profile::router(&context))
        .merge(contact_change::router(&context))
        .merge(two_factor::router(&context))
        .merge(person_event::router(&context))
        .merge(agency_rule::router(&context))
        .merge(terms::router(&context))
        .merge(push_device::router(&context))
        .layer(middleware::from_fn_with_state(
            context,
            client_ip::resolve_client_ip,
        ))
}

#[cfg(test)]
mod tests;
