pub(super) mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AnonymizationPreviewResponse, AnonymizeContactBody, AnonymizeContactErrorBody,
    ContactExportResponse, ListRemovedContactsQuery, MergeComparisonDto, MergeComparisonResponse,
    MergeContactsBody, MergeContactsErrorBody, MergedContactDto, MergedContactResponse,
    RemovedContactListResponse, RestorationPreviewResponse,
};
use super::activity::dto::DealLinkDto;
use super::contact::contact_id;
use crate::application::repositories::traits::ShownToErase;
use crate::application::usecases::privacy::anonymize::{
    AnonymizeAttempt, AnonymizeContactRequest, AnonymizeContactUseCase,
};
use crate::application::usecases::privacy::compare::CompareContactsUseCase;
use crate::application::usecases::privacy::export::{ExportContactRequest, ExportContactUseCase};
use crate::application::usecases::privacy::list_removed::{
    ListRemovedContactsRequest, ListRemovedContactsUseCase,
};
use crate::application::usecases::privacy::merge::{
    MergeAttempt, MergeContactsRequest, MergeContactsUseCase,
};
use crate::application::usecases::privacy::preview_anonymization::{
    PreviewAnonymizationRequest, PreviewAnonymizationUseCase,
};
use crate::application::usecases::privacy::preview_restoration::{
    PreviewRestorationRequest, PreviewRestorationUseCase,
};
use crate::application::usecases::privacy::restore::{
    RestoreContactRequest, RestoreContactUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresPrivacyRepository;

#[derive(OpenApi)]
#[openapi(paths(
    compare_contacts,
    merge_contacts,
    export_contact,
    preview_anonymization,
    anonymize_contact,
    list_removed_contacts,
    preview_restoration,
    restore_contact
))]
pub struct ApiDoc;

#[derive(Clone)]
struct PrivacyState {
    compare: Arc<CompareContactsUseCase>,
    merge: Arc<MergeContactsUseCase>,
    export: Arc<ExportContactUseCase>,
    preview: Arc<PreviewAnonymizationUseCase>,
    anonymize: Arc<AnonymizeContactUseCase>,
    list_removed: Arc<ListRemovedContactsUseCase>,
    preview_restoration: Arc<PreviewRestorationUseCase>,
    restore: Arc<RestoreContactUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let privacy = Arc::new(PostgresPrivacyRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
        context.properties.clone(),
    ));
    Router::new()
        .route("/contacts/removed", get(list_removed_contacts))
        .route("/contacts/{id}/merge", post(merge_contacts))
        .route("/contacts/{id}/merge-comparison", post(compare_contacts))
        .route("/contacts/{id}/exports", post(export_contact))
        .route(
            "/contacts/{id}/anonymize",
            get(preview_anonymization).post(anonymize_contact),
        )
        .route(
            "/contacts/{id}/restoration",
            get(preview_restoration).post(restore_contact),
        )
        .with_state(PrivacyState {
            compare: Arc::new(CompareContactsUseCase::new(privacy.clone())),
            merge: Arc::new(MergeContactsUseCase::new(privacy.clone())),
            export: Arc::new(ExportContactUseCase::new(
                privacy.clone(),
                context.limits.clone(),
            )),
            list_removed: Arc::new(ListRemovedContactsUseCase::new(privacy.clone())),
            preview_restoration: Arc::new(PreviewRestorationUseCase::new(privacy.clone())),
            restore: Arc::new(RestoreContactUseCase::new(privacy.clone())),
            preview: Arc::new(PreviewAnonymizationUseCase::new(privacy.clone())),
            anonymize: Arc::new(AnonymizeContactUseCase::new(
                privacy,
                context.storage.clone(),
            )),
        })
}

fn merge_request(
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<MergeContactsBody>, JsonRejection>,
) -> Result<MergeContactsRequest, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    Ok(MergeContactsRequest {
        id,
        version: body.version,
        other_id: body.other_id,
        other_version: body.other_version,
    })
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/merge-comparison",
    tag = "contact",
    operation_id = "compareContacts",
    params(("id" = Uuid, Path)),
    request_body = MergeContactsBody,
    responses(
        (status = 200, description = "Which documents of the two are different, for the comparison before the merge. Changes nothing", body = MergeComparisonResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage, no customer:document or no workspace yet; in an agency, a broker compares only what they brought", body = ErrorBody),
        (status = 404, description = "One of them is not in this workspace", body = ErrorBody),
        (status = 409, description = "One of them changed meanwhile: read both again; or refused, in an agency, for the same origins that refuse the merge, or because one of them is in a held deal", body = ErrorBody),
        (status = 422, description = "Field other_id: it is the same record", body = ErrorBody),
    )
)]
async fn compare_contacts(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<MergeContactsBody>, JsonRejection>,
) -> Result<Json<MergeComparisonResponse>, UseCaseError> {
    let request = merge_request(id, body)?;
    let fields = state.compare.handle(&actor, request).await?.data;
    let different = fields.into_iter().map(Into::into).collect();
    let data = MergeComparisonDto { different };
    Ok(Json(MergeComparisonResponse { data }))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/merge",
    tag = "contact",
    operation_id = "mergeContacts",
    params(("id" = Uuid, Path, description = "The one that stays")),
    request_body = MergeContactsBody,
    responses(
        (status = 200, description = "The other one is gone for good; what it had is in this one", body = MergedContactResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage or no workspace yet", body = ErrorBody),
        (status = 404, description = "One of them is not in this workspace", body = ErrorBody),
        (status = 409, description = "One of them changed meanwhile: compare again; or refused, in an agency: different origins, or it would drop what who brought the customer filled, or one of them is in a held deal; or refused, in any account, when they are the landlord and the tenant of a rental in force", body = ErrorBody),
        (status = 422, description = "opposite_sides, with the deal where one buys and the other sells; or field document, when the CPF or CNPJ of the two differ", body = MergeContactsErrorBody),
    )
)]
async fn merge_contacts(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<MergeContactsBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let request = merge_request(id, body)?;
    Ok(match state.merge.handle(&actor, request).await?.data {
        MergeAttempt::Merged(contact) => Json(MergedContactResponse {
            data: MergedContactDto {
                id: contact.id(),
                version: contact.version(),
            },
        })
        .into_response(),
        MergeAttempt::OppositeSides {
            deal_id,
            property_title,
        } => {
            let body = MergeContactsErrorBody::opposite_sides(DealLinkDto {
                id: deal_id,
                property_title,
            });
            (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response()
        }
    })
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/exports",
    tag = "contact",
    operation_id = "exportContact",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Everything kept about this person, also when removed from the list, with unmasked documents. Writes an audit record", body = ContactExportResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage and customer:document, or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 429, description = "More than 10 exports in an hour or, in an agency, 50 in a day", body = ErrorBody),
    )
)]
async fn export_contact(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ContactExportResponse>, UseCaseError> {
    let request = ExportContactRequest {
        id: contact_id(id)?,
    };
    let response = state.export.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/anonymize",
    tag = "contact",
    operation_id = "previewAnonymization",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What to show before confirming: the deals where there is another person, and the other records of the same person", body = AnonymizationPreviewResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or already anonymized", body = ErrorBody),
    )
)]
async fn preview_anonymization(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<AnonymizationPreviewResponse>, UseCaseError> {
    let request = PreviewAnonymizationRequest {
        id: contact_id(id)?,
    };
    let response = state.preview.handle(&actor, request).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/anonymize",
    tag = "contact",
    operation_id = "anonymizeContact",
    params(("id" = Uuid, Path)),
    request_body = AnonymizeContactBody,
    responses(
        (status = 204, description = "Erased for good, also when it was already removed from the list. getContact then answers only the name Pessoa removida and anonymized_on"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or already anonymized", body = ErrorBody),
        (status = 409, description = "retention_period: in a deal closed less than 5 years ago, with the close date and the day from which it is allowed, or in a rental that ended less than 5 years ago. refused, with the message to show: in a rental in force. conflict: it would erase a property that is not in erased_property_ids, an authorization that is not in erased_authorization_ids, a file that is not in erased_rental_file_ids, or a unit or reservation that is not in leaving_unit_ids or leaving_reservation_ids would lose its deal, and nothing changed; read the preview again", body = AnonymizeContactErrorBody),
        (status = 422, description = "Field name: it is not the name of the contact", body = ErrorBody),
    )
)]
async fn anonymize_contact(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AnonymizeContactBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    let request = AnonymizeContactRequest {
        id,
        name: body.name,
        shown: ShownToErase {
            property_ids: body.erased_property_ids,
            authorization_ids: body.erased_authorization_ids,
            rental_file_ids: body.erased_rental_file_ids,
            unit_ids: body.leaving_unit_ids,
            reservation_ids: body.leaving_reservation_ids,
        },
    };
    Ok(match state.anonymize.handle(&actor, request).await?.data {
        AnonymizeAttempt::Anonymized => StatusCode::NO_CONTENT.into_response(),
        AnonymizeAttempt::Retained {
            closed_on,
            allowed_on,
            as_owner,
            of_rental,
        } => {
            let body =
                AnonymizeContactErrorBody::retained([closed_on, allowed_on], as_owner, of_rental);
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
    })
}

#[utoipa::path(
    get,
    path = "/contacts/removed",
    tag = "contact",
    operation_id = "listRemovedContacts",
    params(ListRemovedContactsQuery),
    responses(
        (status = 200, description = "Removed from the list, with the data still stored; the last removed first. Without the anonymized and the merged ones", body = RemovedContactListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage or no workspace yet", body = ErrorBody),
        (status = 422, description = "Field text, page or per_page", body = ErrorBody),
    )
)]
async fn list_removed_contacts(
    State(state): State<PrivacyState>,
    actor: Actor,
    query: Result<Query<ListRemovedContactsQuery>, QueryRejection>,
) -> Result<Json<RemovedContactListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListRemovedContactsRequest {
        text: query.text,
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list_removed.handle(&actor, request).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/restoration",
    tag = "contact",
    operation_id = "previewRestoration",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What to show before restoring a removed customer: the follow-ups that go back to the agenda, and who has the same WhatsApp", body = RestorationPreviewResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not removed, anonymized, merged or not in this workspace", body = ErrorBody),
    )
)]
async fn preview_restoration(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<RestorationPreviewResponse>, UseCaseError> {
    let request = PreviewRestorationRequest {
        id: contact_id(id)?,
    };
    let response = state.preview_restoration.handle(&actor, request).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/restoration",
    tag = "contact",
    operation_id = "restoreContact",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "Back in the lists as it was. In an agency, who brought the customer is told"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:manage or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not removed, also when it was already restored, anonymized, merged or not in this workspace", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: a request to erase is open, one to erase the whole customer ended without the document, the same of a customer who arrived from an agency (there it is open until who left answers it), another record has the same CPF or CNPJ, or who brought the customer left the agency. conflict: it changed meanwhile, try again", body = ErrorBody),
    )
)]
async fn restore_contact(
    State(state): State<PrivacyState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let request = RestoreContactRequest {
        id: contact_id(id)?,
    };
    state.restore.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}
