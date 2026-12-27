pub mod dto;
pub mod public;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, patch, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ContactConsentListResponse, CreateLeadFormBody, LeadFormListResponse, LeadFormResponse,
    PageQuery, ReplaceLeadFormKeyBody, UpdateLeadFormBody,
};
use crate::application::usecases::lead_form::dismiss_duplicate::{
    DismissDuplicateRequest, DismissDuplicateUseCase,
};
use crate::application::usecases::lead_form::list::{ListLeadFormsRequest, ListLeadFormsUseCase};
use crate::application::usecases::lead_form::list_consents::{
    ListConsentsRequest, ListConsentsUseCase,
};
use crate::application::usecases::lead_form::register::RegisterLeadFormUseCase;
use crate::application::usecases::lead_form::replace_key::{
    ReplaceLeadFormKeyRequest, ReplaceLeadFormKeyUseCase,
};
use crate::application::usecases::lead_form::update::{
    UpdateLeadFormRequest, UpdateLeadFormUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::{PostgresLeadFormRepository, PostgresSiteLeadRepository};

#[derive(OpenApi)]
#[openapi(paths(
    list_lead_forms,
    create_lead_form,
    update_lead_form,
    replace_lead_form_key,
    dismiss_possible_duplicate,
    list_contact_consents,
    public::receive_site_lead
))]
pub struct ApiDoc;

#[derive(Clone)]
struct LeadFormState {
    list: Arc<ListLeadFormsUseCase>,
    register: Arc<RegisterLeadFormUseCase>,
    update: Arc<UpdateLeadFormUseCase>,
    replace_key: Arc<ReplaceLeadFormKeyUseCase>,
    dismiss_duplicate: Arc<DismissDuplicateUseCase>,
    list_consents: Arc<ListConsentsUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let forms = Arc::new(PostgresLeadFormRepository::new(context.pool.clone()));
    let leads = Arc::new(PostgresSiteLeadRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
        context.property_lock.clone(),
    ));
    let state = LeadFormState {
        list: Arc::new(ListLeadFormsUseCase::new(forms.clone())),
        register: Arc::new(RegisterLeadFormUseCase::new(
            forms.clone(),
            context.members.clone(),
        )),
        update: Arc::new(UpdateLeadFormUseCase::new(
            forms.clone(),
            context.members.clone(),
        )),
        replace_key: Arc::new(ReplaceLeadFormKeyUseCase::new(forms)),
        dismiss_duplicate: Arc::new(DismissDuplicateUseCase::new(leads.clone())),
        list_consents: Arc::new(ListConsentsUseCase::new(leads)),
    };
    Router::new()
        .route("/lead-forms", get(list_lead_forms).post(create_lead_form))
        .route("/lead-forms/{id}", patch(update_lead_form))
        .route("/lead-forms/{id}/key", put(replace_lead_form_key))
        .route(
            "/deals/{id}/possible-duplicate",
            delete(dismiss_possible_duplicate),
        )
        .route("/contacts/{id}/consents", get(list_contact_consents))
        .with_state(state)
        .merge(public::router(context))
}

#[utoipa::path(
    get,
    path = "/lead-forms",
    tag = "lead_form",
    operation_id = "listLeadForms",
    params(PageQuery),
    responses(
        (status = 200, description = "The forms of the workspace, newest first", body = LeadFormListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_lead_forms(
    State(state): State<LeadFormState>,
    actor: Actor,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<LeadFormListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&actor, ListLeadFormsRequest { page })
        .await?;
    Ok(Json(LeadFormListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/lead-forms",
    tag = "lead_form",
    operation_id = "createLeadForm",
    request_body = CreateLeadFormBody,
    responses(
        (status = 201, description = "The new form, already on; of each site only the origin is kept", body = LeadFormResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid field, or a site or a policy without https", body = ErrorBody),
    )
)]
async fn create_lead_form(
    State(state): State<LeadFormState>,
    actor: Actor,
    body: Result<Json<CreateLeadFormBody>, JsonRejection>,
) -> Result<(StatusCode, Json<LeadFormResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state.register.handle(&actor, body.into()).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    patch,
    path = "/lead-forms/{id}",
    tag = "lead_form",
    operation_id = "updateLeadForm",
    params(("id" = Uuid, Path)),
    request_body = UpdateLeadFormBody,
    responses(
        (status = 200, description = "Saved. A new consent_text, notice or policy_url has a new consent_version, and the old ones keep working on the site", body = LeadFormResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Changed by someone else meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, or a site or a policy without https", body = ErrorBody),
    )
)]
async fn update_lead_form(
    State(state): State<LeadFormState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateLeadFormBody>, JsonRejection>,
) -> Result<Json<LeadFormResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("lead_form"))?;
    let Json(body) = body?;
    let request = UpdateLeadFormRequest {
        id,
        version: body.version,
        changes: body.into(),
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/lead-forms/{id}/key",
    tag = "lead_form",
    operation_id = "replaceLeadFormKey",
    params(("id" = Uuid, Path)),
    request_body = ReplaceLeadFormKeyBody,
    responses(
        (status = 200, description = "The form with its new key; the old one stops at once", body = LeadFormResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Changed by someone else meanwhile, or a double click", body = ErrorBody),
    )
)]
async fn replace_lead_form_key(
    State(state): State<LeadFormState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ReplaceLeadFormKeyBody>, JsonRejection>,
) -> Result<Json<LeadFormResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("lead_form"))?;
    let Json(ReplaceLeadFormKeyBody { version }) = body?;
    let request = ReplaceLeadFormKeyRequest { id, version };
    let response = state.replace_key.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/deals/{id}/possible-duplicate",
    tag = "lead_form",
    operation_id = "dismissPossibleDuplicate",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "The deal has no mark, also when it had none"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn dismiss_possible_duplicate(
    State(state): State<LeadFormState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Path(deal_id) = id.map_err(|_| UseCaseError::NotFound("deal"))?;
    let request = DismissDuplicateRequest { deal_id };
    state.dismiss_duplicate.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/consents",
    tag = "lead_form",
    operation_id = "listContactConsents",
    params(("id" = Uuid, Path), PageQuery),
    responses(
        (status = 200, description = "What the person accepted in the forms of the site, newest first", body = ContactConsentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_contact_consents(
    State(state): State<LeadFormState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<ContactConsentListResponse>, UseCaseError> {
    let Path(contact_id) = id.map_err(|_| UseCaseError::NotFound("contact"))?;
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let request = ListConsentsRequest { contact_id, page };
    let response = state.list_consents.handle(&actor, request).await?;
    Ok(Json(ContactConsentListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}
