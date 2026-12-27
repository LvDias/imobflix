use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{ItemsToErase, KeptBy, ListedClosing, ShownToErase};
use crate::application::usecases::erasure::list::ErasureView;
use crate::application::usecases::erasure::request::ErasureAttempt;
use crate::enterprise::entities::{DataBlock, ErasureTarget};
use crate::enterprise::value_objects::retention;
use crate::infra::http::options::{DataBlockDto, DocumentKindDto, ErasureStatusDto, iso_date};
use crate::infra::http::privacy::dto::{
    ErasedPropertyAuthorizationsDto, ErasedRentalFileDto, KeptPropertyFileDto,
    KeptPropertyPhotosDto, LeavingUnitDto, OwnedPropertyDto, PropertyAuthorizationCountDto,
};

#[derive(ToSchema)]
#[schema(
    description = "Without block and document_id, the whole customer. block is never name, whatsapp or email. file is the written request of the person: PDF, JPG, PNG or WebP up to 20 MB. The five lists only count for the whole customer: each id is a field of its own, with the name repeated, and comes from getErasureItems. 409 conflict when something else would leave"
)]
#[allow(dead_code)]
pub struct RequestErasureBody {
    #[schema(max_length = 500)]
    reason: String,
    current_password: String,
    block: Option<DataBlockDto>,
    document_id: Option<Uuid>,
    /// Every one of properties with has_other_owners false.
    erased_property_ids: Option<Vec<Uuid>>,
    /// The ids of every line of erased_property_authorizations.
    erased_authorization_ids: Option<Vec<Uuid>>,
    /// Every one of erased_rental_files.
    erased_rental_file_ids: Option<Vec<Uuid>>,
    /// Every one of leaving_units.
    leaving_unit_ids: Option<Vec<Uuid>>,
    /// The reservation_ids of every line of leaving_units.
    leaving_reservation_ids: Option<Vec<Uuid>>,
    #[schema(value_type = Option<String>, format = Binary)]
    file: Option<Vec<u8>>,
}

#[derive(ToSchema)]
#[schema(
    description = "file is the written request of the person: PDF, JPG, PNG or WebP up to 20 MB. current_password only after contest_until (attach_needs_password)"
)]
#[allow(dead_code)]
pub struct AttachErasureBody {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    current_password: Option<String>,
}

#[derive(Default)]
pub struct ErasureForm {
    pub reason: String,
    pub current_password: String,
    block: Option<String>,
    document_id: Option<String>,
    pub shown: ShownToErase,
    pub file: Option<Vec<u8>>,
}

impl ErasureForm {
    pub fn add(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), UseCaseError> {
        if name == "file" {
            self.file = Some(bytes);
            return Ok(());
        }
        let field = match name {
            "reason" => "reason",
            "current_password" => "current_password",
            "block"
            | "document_id"
            | "erased_property_ids"
            | "erased_authorization_ids"
            | "erased_rental_file_ids"
            | "leaving_unit_ids"
            | "leaving_reservation_ids" => "target",
            // Ignored, a misspelled item would ask for the whole customer.
            _ => return Err(UseCaseError::validation("target", "Escolha o que apagar.")),
        };
        let text = String::from_utf8(bytes)
            .map_err(|_| UseCaseError::validation(field, "Este texto não pôde ser lido."))?;
        match name {
            "reason" => self.reason = text,
            "current_password" => self.current_password = text,
            "block" => self.block = Some(text),
            "document_id" => self.document_id = Some(text),
            list => {
                let id = Uuid::parse_str(&text)
                    .map_err(|_| UseCaseError::validation("target", "Escolha o que apagar."))?;
                match list {
                    "erased_property_ids" => self.shown.property_ids.push(id),
                    "erased_authorization_ids" => self.shown.authorization_ids.push(id),
                    "leaving_unit_ids" => self.shown.unit_ids.push(id),
                    "leaving_reservation_ids" => self.shown.reservation_ids.push(id),
                    _ => self.shown.rental_file_ids.push(id),
                }
            }
        }
        Ok(())
    }

    pub fn target(&self) -> Result<ErasureTarget, UseCaseError> {
        let target = match (&self.block, &self.document_id) {
            (None, None) => Some(ErasureTarget::Contact),
            (Some(block), None) => DataBlock::parse(block)
                .filter(|block| !block.always_goes())
                .map(ErasureTarget::Block),
            (None, Some(id)) => Uuid::parse_str(id).ok().map(ErasureTarget::File),
            (Some(_), Some(_)) => None,
        };
        target.ok_or_else(|| UseCaseError::validation("target", "Escolha o que apagar."))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ContestErasureBody {
    #[schema(max_length = 500)]
    pub reason: String,
    /// Whether the page said that the written request was attached. 409 conflict when that changed: contesting no longer stops it.
    pub is_attached: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct AnswerClosingBody {
    /// true: the closed deals keep the data for 5 years. false: they do not, also the ones closed later, and the request goes on.
    pub keeps_data: bool,
    /// The closing_id of every deal that the page showed with is_confirmed false. 409 conflict when they changed.
    pub closing_ids: Vec<Uuid>,
    /// Only when keeps_data is false.
    pub current_password: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct ConfirmErasureItemsBody {
    pub current_password: String,
    /// Every one of properties with has_other_owners false. 409 conflict when something else would leave.
    #[serde(default)]
    pub erased_property_ids: Vec<Uuid>,
    /// The ids of every line of erased_property_authorizations.
    #[serde(default)]
    pub erased_authorization_ids: Vec<Uuid>,
    /// Every one of erased_rental_files.
    #[serde(default)]
    pub erased_rental_file_ids: Vec<Uuid>,
    /// Every one of leaving_units.
    #[serde(default)]
    pub leaving_unit_ids: Vec<Uuid>,
    /// The reservation_ids of every line of leaving_units.
    #[serde(default)]
    pub leaving_reservation_ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What erasing the whole customer would do to the properties today, as getAnonymizationPreview says it. Nothing about a hold or a departure"
)]
struct ErasureItemsDto {
    /// What the person owns, removed ones too. Without other owners it is erased, except code, purpose, category, city, status and prices.
    properties: Vec<OwnedPropertyDto>,
    erased_property_authorizations: Vec<ErasedPropertyAuthorizationsDto>,
    erased_rental_files: Vec<ErasedRentalFileDto>,
    /// The units that lose the deals of the customer.
    leaving_units: Vec<LeavingUnitDto>,
    kept_property_files: Vec<KeptPropertyFileDto>,
    kept_property_photos: Vec<KeptPropertyPhotosDto>,
    kept_property_authorizations: Vec<PropertyAuthorizationCountDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ErasureItemsResponse {
    data: ErasureItemsDto,
}

fn all<T, D: From<T>>(items: Vec<T>) -> Vec<D> {
    items.into_iter().map(Into::into).collect()
}

impl From<ItemsToErase> for ErasureItemsResponse {
    fn from(items: ItemsToErase) -> Self {
        let inside = items.in_properties;
        Self {
            data: ErasureItemsDto {
                properties: all(items.properties),
                erased_property_authorizations: all(inside.erased_authorizations),
                erased_rental_files: all(inside.rental_files),
                leaving_units: all(inside.leaving_units),
                kept_property_files: all(inside.kept_files),
                kept_property_photos: all(inside.kept_photos),
                kept_property_authorizations: all(inside.kept_authorizations),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct RequestErasureResponseDto {
    data: ErasureAttemptDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "id when it was asked; the two dates when a closed deal or a rental that ended keeps the data"
)]
struct ErasureAttemptDto {
    id: Option<Uuid>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    closed_on: Option<Date>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    allowed_on: Option<Date>,
    /// What keeps the data is a rental that ended, and closed_on is its end.
    of_rental: bool,
}

impl RequestErasureResponseDto {
    pub fn new(attempt: ErasureAttempt) -> (StatusCode, Self) {
        let (status, data) = match attempt {
            ErasureAttempt::Opened(id) => (
                StatusCode::CREATED,
                ErasureAttemptDto {
                    id: Some(id),
                    closed_on: None,
                    allowed_on: None,
                    of_rental: false,
                },
            ),
            ErasureAttempt::Retained { from, allowed_on } => (
                StatusCode::OK,
                ErasureAttemptDto {
                    id: None,
                    closed_on: Some(from.closed_on),
                    allowed_on: Some(allowed_on),
                    of_rental: from.of_rental,
                },
            ),
        };
        (status, Self { data })
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListErasuresQuery {
    #[param(inline)]
    pub status: Option<ErasureStatusDto>,
    pub contact_id: Option<Uuid>,
    /// What waits for the reader: they can still contest, or have to attach the document.
    pub answerable: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct ErasureListResponse {
    data: Vec<ErasureDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum KeptByDto {
    Deal,
    RentalInForce,
    EndedRental,
}

impl From<KeptBy> for KeptByDto {
    fn from(kept: KeptBy) -> Self {
        match kept {
            KeptBy::Deal => Self::Deal,
            KeptBy::RentalInForce => Self::RentalInForce,
            KeptBy::EndedRental => Self::EndedRental,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The ids of people are of members. Without block and document_id, the whole customer. closed_by_id: who cancelled; null when the system did, because the customer was erased another way. contact_name, both reasons, closed_by_id and document_kind are null when the reader does not see the customer now. The last day of each term still counts. retained_until: a closed deal or a rental that ended keeps the data, and the request waits for that day. closings, waiting_since, kept_anyway_until, is_late, refused_at and refused_by_id are only for who can answer"
)]
struct ErasureDto {
    id: Uuid,
    contact_id: Uuid,
    contact_name: Option<String>,
    /// The customer has no page anymore: show the name without a link.
    is_contact_removed: bool,
    /// The customer left with the broker: applied means that the copy of the agency was erased, and says nothing of the one that went.
    is_only_agency_copy: bool,
    /// Only for the owner and the admins: false says nothing to the others. Open, it waits until the copy of a property that left with the broker is made, because the agency keeps the only one. Also before its term is over.
    waits_for_property_copy: bool,
    block: Option<DataBlockDto>,
    document_id: Option<Uuid>,
    status: ErasureStatusDto,
    broker_id: Uuid,
    requested_by_id: Uuid,
    reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    contest_until: Date,
    #[serde(with = "time::serde::rfc3339::option")]
    contested_at: Option<OffsetDateTime>,
    contest_reason: Option<String>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    attach_until: Option<Date>,
    #[serde(with = "time::serde::rfc3339::option")]
    attached_at: Option<OffsetDateTime>,
    attached_by_id: Option<Uuid>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    retained_until: Option<Date>,
    /// Only for the owner and the admins, and only while open: null says nothing to the others. rental_in_force comes also before the term is over: nothing is erased while the rental lasts, and there is no date. The other two explain retained_until or, before it exists, kept_anyway_until, and then only for who can answer.
    kept_by: Option<KeptByDto>,
    #[serde(with = "time::serde::rfc3339::option")]
    closed_at: Option<OffsetDateTime>,
    closed_by_id: Option<Uuid>,
    document_kind: Option<DocumentKindDto>,
    can_contest: bool,
    can_attach: bool,
    /// Attaching now erases soon after, so it takes current_password.
    attach_needs_password: bool,
    can_cancel: bool,
    can_open_document: bool,
    /// A deal was closed after the request, and nothing is erased before an owner or admin says whether it keeps the data.
    waits_for_answer: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    waiting_since: Option<OffsetDateTime>,
    /// What leaves of the properties is no longer what was confirmed: nothing is erased before confirmErasureItems. Only for who can answer.
    #[serde(with = "time::serde::rfc3339::option")]
    items_waiting_since: Option<OffsetDateTime>,
    /// While it waits for an answer: another closed deal keeps the data until this day even if the answer is no. The latest day, when there are several.
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    kept_anyway_until: Option<Date>,
    /// 15 days or more without an answer.
    is_late: bool,
    /// Nobody of the account can answer: another admin has to be invited.
    nobody_can_answer: bool,
    can_answer_closing: bool,
    /// The no, which also covers what is closed later. It can still become a yes.
    #[serde(with = "time::serde::rfc3339::option")]
    refused_at: Option<OffsetDateTime>,
    refused_by_id: Option<Uuid>,
    closings: Vec<ErasureClosingDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A deal closed after the request, and not reopened. recorded_at is when it was closed here; closed_on, the date typed"
)]
struct ErasureClosingDto {
    closing_id: Uuid,
    deal_id: Uuid,
    property_title: Option<String>,
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    closed_on: Date,
    /// Confirmed, it keeps the data until this day.
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    keeps_until: Date,
    closed_by_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    is_confirmed: bool,
}

impl From<ListedClosing> for ErasureClosingDto {
    fn from(closing: ListedClosing) -> Self {
        Self {
            closing_id: closing.closing_id,
            deal_id: closing.deal_id,
            property_title: closing.property_title,
            closed_on: closing.closed_on,
            keeps_until: retention::may_erase_from(closing.closed_on),
            closed_by_id: closing.closed_by,
            recorded_at: closing.recorded_at,
            is_confirmed: closing.is_confirmed,
        }
    }
}

impl ErasureListResponse {
    pub fn new(erasures: Vec<ErasureView>, meta: PageMeta) -> Self {
        let data = erasures
            .into_iter()
            .map(|view| {
                let listed = view.listed;
                let (block, document_id) = match listed.target {
                    ErasureTarget::Contact => (None, None),
                    ErasureTarget::Block(block) => (Some(block.into()), None),
                    ErasureTarget::File(id) => (None, Some(id)),
                };
                ErasureDto {
                    id: listed.id,
                    contact_id: listed.contact_id,
                    contact_name: listed.contact_name,
                    is_contact_removed: listed.is_contact_removed,
                    is_only_agency_copy: listed.is_only_agency_copy,
                    waits_for_property_copy: listed.waits_for_property_copy,
                    block,
                    document_id,
                    status: listed.status.into(),
                    broker_id: listed.broker_member_id,
                    requested_by_id: listed.requested_by,
                    reason: listed.reason,
                    created_at: listed.created_at,
                    contest_until: listed.terms.contest_until,
                    contested_at: listed.contested_at,
                    contest_reason: listed.contest_reason,
                    attach_until: listed.terms.attach_until,
                    attached_at: listed.attached_at,
                    attached_by_id: listed.attached_by,
                    retained_until: listed.retained_until,
                    kept_by: listed.kept_by.map(Into::into),
                    closed_at: listed.closed_at,
                    closed_by_id: listed.closed_by,
                    document_kind: listed.document_kind.map(Into::into),
                    can_contest: view.can_contest,
                    can_attach: view.can_attach,
                    attach_needs_password: view.attaching_takes_the_password,
                    can_cancel: view.can_cancel,
                    can_open_document: view.can_open_document,
                    waits_for_answer: view.waits_for_answer,
                    waiting_since: listed.question_since,
                    items_waiting_since: listed.items_since,
                    kept_anyway_until: listed.kept_anyway_until,
                    is_late: view.is_late,
                    nobody_can_answer: view.nobody_can_answer,
                    can_answer_closing: view.can_answer_closing,
                    refused_at: listed.refused_at,
                    refused_by_id: listed.refused_by,
                    closings: listed.closings.into_iter().map(Into::into).collect(),
                }
            })
            .collect();
        Self { data, meta }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ErasureDocumentResponse {
    data: ErasureDocumentDto,
}

#[derive(Serialize, ToSchema)]
struct ErasureDocumentDto {
    url: String,
}

impl ErasureDocumentResponse {
    pub fn new(url: String) -> Self {
        Self {
            data: ErasureDocumentDto { url },
        }
    }
}
