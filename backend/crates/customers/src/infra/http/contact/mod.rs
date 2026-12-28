pub mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, Channel, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    BirthdayListResponse, ContactListResponse, ContactMatchListResponse, ContactMatchesBody,
    ContactResponse, ListBirthdaysQuery, ListContactsQuery, RegisterContactBody,
    RevealContactFieldBody, RevealContactFieldResponse, RevealedContactFieldDto,
    SearchContactsBody, UpdateContactBody,
};
use crate::application::usecases::contact::get::{GetContactRequest, GetContactUseCase};
use crate::application::usecases::contact::list::{ListContactsRequest, ListContactsUseCase};
use crate::application::usecases::contact::list_birthdays::{
    ListBirthdaysRequest, ListBirthdaysUseCase,
};
use crate::application::usecases::contact::list_matches::ListContactMatchesUseCase;
use crate::application::usecases::contact::register::{
    RegisterContactRequest, RegisterContactUseCase,
};
use crate::application::usecases::contact::remove::{RemoveContactRequest, RemoveContactUseCase};
use crate::application::usecases::contact::reveal::{
    RevealContactFieldRequest, RevealContactFieldUseCase,
};
use crate::application::usecases::contact::search::{SearchContactsRequest, SearchContactsUseCase};
use crate::application::usecases::contact::update::{UpdateContactRequest, UpdateContactUseCase};
use crate::context::CustomersContext;
use crate::enterprise::value_objects::WhatsApp;
use crate::infra::database::PostgresContactRepository;
use crate::infra::http::period::period;

#[derive(OpenApi)]
#[openapi(paths(
    list_contacts,
    register_contact,
    search_contacts,
    list_contact_matches,
    list_birthdays,
    get_contact,
    update_contact,
    remove_contact,
    reveal_contact_field
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ContactState {
    get: Arc<GetContactUseCase>,
    list: Arc<ListContactsUseCase>,
    list_birthdays: Arc<ListBirthdaysUseCase>,
    list_matches: Arc<ListContactMatchesUseCase>,
    register: Arc<RegisterContactUseCase>,
    remove: Arc<RemoveContactUseCase>,
    reveal: Arc<RevealContactFieldUseCase>,
    search: Arc<SearchContactsUseCase>,
    update: Arc<UpdateContactUseCase>,
    referrals: bool,
}

impl ContactState {
    /// The chat does not read the referrals.
    fn has_referrals(&self, actor: &Actor) -> bool {
        self.referrals && actor.channel() == Channel::Web
    }
}

pub fn router(context: &CustomersContext) -> Router {
    let contacts = Arc::new(PostgresContactRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
        context.properties.clone(),
    ));
    let state = ContactState {
        get: Arc::new(GetContactUseCase::new(
            contacts.clone(),
            context.members.clone(),
        )),
        list: Arc::new(ListContactsUseCase::new(contacts.clone())),
        list_birthdays: Arc::new(ListBirthdaysUseCase::new(contacts.clone())),
        list_matches: Arc::new(ListContactMatchesUseCase::new(contacts.clone())),
        register: Arc::new(RegisterContactUseCase::new(contacts.clone())),
        remove: Arc::new(RemoveContactUseCase::new(contacts.clone())),
        reveal: Arc::new(RevealContactFieldUseCase::new(
            contacts.clone(),
            context.limits.clone(),
        )),
        search: Arc::new(SearchContactsUseCase::new(contacts.clone())),
        update: Arc::new(UpdateContactUseCase::new(contacts)),
        referrals: context.referrals_enabled,
    };
    Router::new()
        .route("/contacts", get(list_contacts).post(register_contact))
        .route("/contacts/searches", post(search_contacts))
        .route("/contacts/matches", post(list_contact_matches))
        .route("/contacts/birthdays", get(list_birthdays))
        .route(
            "/contacts/{id}",
            get(get_contact)
                .patch(update_contact)
                .delete(remove_contact),
        )
        .route("/contacts/{id}/reveals", post(reveal_contact_field))
        .with_state(state)
}

pub fn contact_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("contact"))
}

#[utoipa::path(
    get,
    path = "/contacts",
    tag = "contact",
    operation_id = "listContacts",
    params(ListContactsQuery),
    responses(
        (status = 200, description = "By name. text looks at name, WhatsApp and e-mail; source at the contact and its leads; arrival=pending, who came with the broker from an agency and is not told and checked yet; referrals=made, who referred a customer that the reader sees. A CPF or CNPJ goes to searchContacts", body = ContactListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query. Field referrals: the referrals are off", body = ErrorBody),
    )
)]
async fn list_contacts(
    State(state): State<ContactState>,
    actor: Actor,
    query: Result<Query<ListContactsQuery>, QueryRejection>,
) -> Result<Json<ContactListResponse>, UseCaseError> {
    let Query(query) = query?;
    let has_referrals = state.has_referrals(&actor);
    if query.referrals.is_some() && !has_referrals {
        return Err(UseCaseError::validation(
            "referrals",
            "Este filtro não está disponível.",
        ));
    }
    let request = ListContactsRequest {
        page: PageRequest::new(query.page, query.per_page)?,
        text: query.text,
        profile: query.profile.map(Into::into),
        label_id: query.label_id,
        source: query.source.map(Into::into),
        has_pending_arrival: query.arrival.is_some(),
        has_made_referral: query.referrals.is_some(),
    };
    let response = state.list.handle(&actor, request).await?;
    let contacts = ContactListResponse::new(response.data, response.meta);
    Ok(Json(contacts.with_referrals(has_referrals)))
}

#[utoipa::path(
    post,
    path = "/contacts",
    tag = "contact",
    operation_id = "registerContact",
    request_body = RegisterContactBody,
    responses(
        (status = 201, description = "Registered", body = ContactResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or a document without customer:document", body = ErrorBody),
        (status = 422, description = "Invalid field, or a document that is in another contact (field document). Field ownership: missing in an agency, or sent in an individual account", body = ErrorBody),
    )
)]
async fn register_contact(
    State(state): State<ContactState>,
    actor: Actor,
    body: Result<Json<RegisterContactBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ContactResponse>), UseCaseError> {
    let Json(mut body) = body?;
    let request = RegisterContactRequest {
        name: std::mem::take(&mut body.name),
        whatsapp: WhatsApp::parse(&body.whatsapp)?,
        ownership: body.ownership.map(Into::into),
        details: body.details()?,
    };
    let response = state.register.handle(&actor, request).await?;
    let contact = ContactResponse::from(response.data);
    let contact = contact.with_referrals(state.has_referrals(&actor));
    Ok((StatusCode::CREATED, Json(contact)))
}

#[utoipa::path(
    post,
    path = "/contacts/searches",
    tag = "contact",
    operation_id = "searchContacts",
    request_body = SearchContactsBody,
    responses(
        (status = 200, description = "Contacts with this document, or, for document_or_whatsapp, with this document or WhatsApp. Without customer:document, document_or_whatsapp looks only at the WhatsApp", body = ContactListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or document without customer:document", body = ErrorBody),
        (status = 422, description = "Invalid term", body = ErrorBody),
    )
)]
async fn search_contacts(
    State(state): State<ContactState>,
    actor: Actor,
    body: Result<Json<SearchContactsBody>, JsonRejection>,
) -> Result<Json<ContactListResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = SearchContactsRequest {
        page: body.page()?,
        term: body.term()?,
    };
    let response = state.search.handle(&actor, request).await?;
    Ok(Json(ContactListResponse::new(response.data, response.meta)))
}

#[utoipa::path(
    post,
    path = "/contacts/matches",
    tag = "contact",
    operation_id = "listContactMatches",
    request_body = ContactMatchesBody,
    responses(
        (status = 200, description = "At most 5 contacts that may be the same person, the strongest first; ask before saving a new contact or card", body = ContactMatchListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid name, whatsapp or email", body = ErrorBody),
    )
)]
async fn list_contact_matches(
    State(state): State<ContactState>,
    actor: Actor,
    body: Result<Json<ContactMatchesBody>, JsonRejection>,
) -> Result<Json<ContactMatchListResponse>, UseCaseError> {
    let Json(body) = body?;
    let response = state.list_matches.handle(&actor, body.try_into()?).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/contacts/birthdays",
    tag = "contact",
    operation_id = "listBirthdays",
    params(ListBirthdaysQuery),
    responses(
        (status = 200, description = "From today to 30 days ahead, or from and to, both or none and at most 42 days. The nearest first. February 29 is on the 28th in common years", body = BirthdayListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_birthdays(
    State(state): State<ContactState>,
    actor: Actor,
    query: Result<Query<ListBirthdaysQuery>, QueryRejection>,
) -> Result<Json<BirthdayListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListBirthdaysRequest {
        period: period(query.from, query.to)?,
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list_birthdays.handle(&actor, request).await?;
    Ok(Json(BirthdayListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    get,
    path = "/contacts/{id}",
    tag = "contact",
    operation_id = "getContact",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = ContactResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn get_contact(
    State(state): State<ContactState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ContactResponse>, UseCaseError> {
    let id = contact_id(id)?;
    let response = state.get.handle(&actor, GetContactRequest { id }).await?;
    Ok(Json(
        ContactResponse::from(response.data)
            .with_hold(response.hold)
            .with_referrals(state.has_referrals(&actor)),
    ))
}

#[utoipa::path(
    patch,
    path = "/contacts/{id}",
    tag = "contact",
    operation_id = "updateContact",
    params(("id" = Uuid, Path)),
    request_body = UpdateContactBody,
    responses(
        (status = 200, description = "Saved", body = ContactResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or a document without customer:document", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Someone else saved it first; or refused: empties what who brought the customer filled", body = ErrorBody),
        (status = 422, description = "Invalid field, or a document that is in another contact (field document)", body = ErrorBody),
    )
)]
async fn update_contact(
    State(state): State<ContactState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateContactBody>, JsonRejection>,
) -> Result<Json<ContactResponse>, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    let request = UpdateContactRequest {
        id,
        version: body.version,
        changes: body.changes()?,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(
        ContactResponse::from(response.data).with_referrals(state.has_referrals(&actor)),
    ))
}

#[utoipa::path(
    delete,
    path = "/contacts/{id}",
    tag = "contact",
    operation_id = "removeContact",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed", body = ContactResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "It is in a deal or has a file, with the same text for both, or in an agency someone else brought it. In a rental in force, the message has the code of the property only for who has customer:document. In an agency, without property:manage the text is the same for a rental and for an ownership", body = ErrorBody),
    )
)]
async fn remove_contact(
    State(state): State<ContactState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ContactResponse>, UseCaseError> {
    let id = contact_id(id)?;
    let response = state
        .remove
        .handle(&actor, RemoveContactRequest { id })
        .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/reveals",
    tag = "contact",
    operation_id = "revealContactField",
    params(("id" = Uuid, Path)),
    request_body = RevealContactFieldBody,
    responses(
        (status = 200, description = "Plain value; writes an audit record", body = RevealContactFieldResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the field is empty", body = ErrorBody),
        (status = 422, description = "Unknown field", body = ErrorBody),
        (status = 429, description = "More than 30 reveals in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn reveal_contact_field(
    State(state): State<ContactState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RevealContactFieldBody>, JsonRejection>,
) -> Result<Json<RevealContactFieldResponse>, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    let request = RevealContactFieldRequest {
        id,
        field: body.into(),
    };
    let response = state.reveal.handle(&actor, request).await?;
    Ok(Json(RevealContactFieldResponse {
        data: RevealedContactFieldDto {
            value: response.data,
        },
    }))
}
