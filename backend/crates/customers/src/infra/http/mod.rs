mod activity;
mod arrival;
mod broker_request;
mod checklist;
mod closing;
pub(crate) mod contact;
mod contact_document;
mod contract_template;
mod deal;
mod departure;
mod departure_record;
mod departure_request;
mod erasure;
mod follow_up;
mod label;
mod lead;
mod lead_form;
mod open_proposal;
mod options;
mod owner_notice;
mod ownership;
mod period;
mod privacy;
mod property_match;
mod referral;
mod request_to_answer;
mod stage;

use axum::Router;
use utoipa::OpenApi;

pub use self::lead_form::public::receive_site_lead_use_case;
use crate::context::CustomersContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        stage::ApiDoc::openapi()
            .merge_from(contact::ApiDoc::openapi())
            .merge_from(deal::ApiDoc::openapi())
            .merge_from(lead::ApiDoc::openapi())
            .merge_from(activity::ApiDoc::openapi())
            .merge_from(open_proposal::ApiDoc::openapi())
            .merge_from(follow_up::ApiDoc::openapi())
            .merge_from(contact_document::ApiDoc::openapi())
            .merge_from(label::ApiDoc::openapi())
            .merge_from(checklist::ApiDoc::openapi())
            .merge_from(closing::ApiDoc::openapi())
            .merge_from(lead_form::ApiDoc::openapi())
            .merge_from(privacy::ApiDoc::openapi())
            .merge_from(erasure::ApiDoc::openapi())
            .merge_from(request_to_answer::ApiDoc::openapi())
            .merge_from(owner_notice::ApiDoc::openapi())
            .merge_from(ownership::ApiDoc::openapi())
            .merge_from(departure::ApiDoc::openapi())
            .merge_from(departure_record::ApiDoc::openapi())
            .merge_from(departure_request::ApiDoc::openapi())
            .merge_from(broker_request::ApiDoc::openapi())
            .merge_from(arrival::ApiDoc::openapi())
            .merge_from(contract_template::ApiDoc::openapi())
            .merge_from(referral::ApiDoc::openapi())
            .merge_from(property_match::ApiDoc::openapi())
    }
}

pub use contract_template::router as contract_templates_router;
pub use open_proposal::router as open_proposals_router;

pub fn router(context: &CustomersContext) -> Router {
    Router::new()
        .merge(stage::router(context))
        .merge(contact::router(context))
        .merge(deal::router(context))
        .merge(lead::router(context))
        .merge(activity::router(context))
        .merge(follow_up::router(context))
        .merge(contact_document::router(context))
        .merge(label::router(context))
        .merge(checklist::router(context))
        .merge(closing::router(context))
        .merge(lead_form::router(context))
        .merge(privacy::router(context))
        .merge(erasure::router(context))
        .merge(request_to_answer::router(context))
        .merge(owner_notice::router(context))
        .merge(ownership::router(context))
        .merge(departure::router(context))
        .merge(departure_record::router(context))
        .merge(departure_request::router(context))
        .merge(broker_request::router(context))
        .merge(arrival::router(context))
        .merge(referral::router(context))
        .merge(property_match::router(context))
}
