use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use shared_kernel::{ClientIp, ErrorBody, UseCaseError};
use uuid::Uuid;

use super::dto::{SiteLeadBody, SiteLeadResponse};
use crate::application::usecases::lead_form::open::{
    OpenForm, OpenLeadFormRequest, OpenLeadFormUseCase,
};
use crate::application::usecases::lead_form::receive::{
    ReceiveSiteLeadRequest, ReceiveSiteLeadUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::{PostgresLeadFormRepository, PostgresSiteLeadRepository};

const MAX_BODY_BYTES: usize = 16 * 1024;

#[derive(Clone)]
struct PublicState {
    open: Arc<OpenLeadFormUseCase>,
    receive: Arc<ReceiveSiteLeadUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let pool = &context.pool;
    let forms = Arc::new(PostgresLeadFormRepository::new(pool.clone()));
    let state = PublicState {
        open: Arc::new(OpenLeadFormUseCase::new(forms, context.members.clone())),
        receive: Arc::new(receive_site_lead_use_case(context)),
    };
    Router::new()
        .route(
            "/public/lead-forms/{key}/leads",
            post(receive_site_lead).options(allow_site),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}

/// The same one for the form in the site of the broker and for the one in the site that we host.
pub fn receive_site_lead_use_case(context: &CustomersContext) -> ReceiveSiteLeadUseCase {
    let leads = PostgresSiteLeadRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
        context.property_lock.clone(),
    );
    ReceiveSiteLeadUseCase::new(
        Arc::new(leads),
        context.members.clone(),
        context.property_directory.clone(),
        context.limits.clone(),
        context.site_form_limits,
    )
}

impl PublicState {
    async fn open(
        &self,
        key: Result<Path<Uuid>, PathRejection>,
        headers: &HeaderMap,
    ) -> Result<(OpenForm, HeaderMap), UseCaseError> {
        let Path(key) = key.map_err(|_| UseCaseError::NotFound("lead_form"))?;
        let origin = headers.get(header::ORIGIN);
        let request = OpenLeadFormRequest {
            key,
            origin: origin
                .and_then(|origin| origin.to_str().ok())
                .map(String::from),
        };
        let open = self.open.handle(request).await?.data;
        let mut cors = HeaderMap::new();
        cors.insert(header::VARY, HeaderValue::from_static("origin"));
        if let Some(origin) = origin {
            cors.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
        }
        Ok((open, cors))
    }
}

async fn allow_site(
    State(state): State<PublicState>,
    key: Result<Path<Uuid>, PathRejection>,
    headers: HeaderMap,
) -> Result<Response, UseCaseError> {
    let (_, cors) = state.open(key, &headers).await?;
    let preflight = [
        (header::ACCESS_CONTROL_ALLOW_METHODS, "POST"),
        (header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type"),
        (header::ACCESS_CONTROL_MAX_AGE, "600"),
    ];
    Ok((StatusCode::NO_CONTENT, cors, preflight).into_response())
}

#[utoipa::path(
    post,
    path = "/public/lead-forms/{key}/leads",
    tag = "lead_form",
    operation_id = "receiveSiteLead",
    description = "Called by the site of the broker, without a session. CORS answers only to the sites of the form, without credentials. At most 16 KB",
    params(("key" = Uuid, Path)),
    request_body = SiteLeadBody,
    responses(
        (status = 202, description = "Always the same answer: a new person, a known one, a repeated submission_id, a filled trap field or too many of the same WhatsApp", body = SiteLeadResponse),
        (status = 403, description = "A site that is not in the form", body = ErrorBody),
        (status = 404, description = "Unknown key, a form that is off or a suspended account", body = ErrorBody),
        (status = 422, description = "Invalid field or no consent; nothing is stored", body = ErrorBody),
        (status = 429, description = "Too many from this address or to this form; see Retry-After", body = ErrorBody),
    )
)]
async fn receive_site_lead(
    State(state): State<PublicState>,
    key: Result<Path<Uuid>, PathRejection>,
    client_ip: ClientIp,
    headers: HeaderMap,
    body: Result<Json<SiteLeadBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let (open, cors) = state.open(key, &headers).await?;
    let received = async {
        let Json(body) = body?;
        let request = ReceiveSiteLeadRequest {
            open,
            client: client_ip.limit_subject(),
            fields: body.into(),
        };
        state.receive.handle(request).await?;
        Ok::<_, UseCaseError>((StatusCode::ACCEPTED, Json(SiteLeadResponse::received())))
    };
    Ok((cors, received.await).into_response())
}
