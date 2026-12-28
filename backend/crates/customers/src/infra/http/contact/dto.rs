use serde::{Deserialize, Serialize};
use shared_kernel::{Document, DocumentType, PageMeta, PageRequest, UseCaseError, clock};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{
    BirthdayContact, ContactMatch, ContactOrigin, ContactRecord, ContactSummary, LabelTag,
    OpenOwnershipRequest, RepeatedContact,
};
use crate::application::usecases::contact::ContactChanges;
use crate::application::usecases::contact::list_matches::ListContactMatchesRequest;
use crate::application::usecases::contact::reveal::RevealableField;
use crate::application::usecases::contact::search::IdentityTerm;
use crate::application::usecases::departure::HoldShown;
use crate::enterprise::value_objects::{Email, Rg, WhatsApp, birthday};
use crate::infra::http::options::{
    ChosenOwnershipDto, ContactProfileDto, ContactTypeDto, DataBlockDto, LeadSourceDto,
    LegalBasisDto, MaritalStatusDto, OwnershipDto, sent,
};

const MIN_CHARS_TO_SHOW_ENDING: usize = 6;
const ENDING_CHARS: usize = 2;

#[derive(Serialize, ToSchema)]
pub struct LabelTagDto {
    id: Uuid,
    name: String,
    #[schema(example = "blue")]
    color: String,
}

impl From<LabelTag> for LabelTagDto {
    fn from(label: LabelTag) -> Self {
        Self {
            id: label.id,
            name: label.name,
            color: label.color,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContactDocumentTypeDto {
    Cpf,
    Cnpj,
}

impl From<DocumentType> for ContactDocumentTypeDto {
    fn from(document_type: DocumentType) -> Self {
        match document_type {
            DocumentType::Cpf => Self::Cpf,
            DocumentType::Cnpj => Self::Cnpj,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct MaskedContactDocumentDto {
    r#type: ContactDocumentTypeDto,
    #[schema(example = "25")]
    ending: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The ending is null when the number is too short to show part of it")]
struct MaskedRgDto {
    #[schema(example = "67")]
    ending: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct ContactDto {
    id: Uuid,
    version: i64,
    contact_type: ContactTypeDto,
    name: String,
    whatsapp: String,
    email: Option<String>,
    document: Option<MaskedContactDocumentDto>,
    rg: Option<MaskedRgDto>,
    rg_issuer: Option<String>,
    #[schema(format = Date)]
    birth_date: Option<String>,
    age: Option<i32>,
    marital_status: Option<MaritalStatusDto>,
    profession: Option<String>,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    profiles: Vec<ContactProfileDto>,
    labels: Vec<LabelTagDto>,
    notes: Option<String>,
    #[schema(format = Date)]
    first_contact_on: String,
    source: Option<LeadSourceDto>,
    legal_basis: LegalBasisDto,
    external_reference: Option<String>,
    #[schema(format = Date)]
    #[serde(skip_serializing_if = "Option::is_none")]
    anonymized_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<ContactOriginDto>,
    /// Only from getContact, while a deal of a broker who left the agency holds the customer.
    #[serde(skip_serializing_if = "Option::is_none")]
    hold: Option<ContactHoldDto>,
    /// Only when true, from getContact, registerContact and updateContact: the referrals are on, and getReferral answers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    has_referrals: bool,
}

#[derive(Serialize, ToSchema)]
struct ContactHoldDto {
    /// The last day. After it, or before if the deal ends, the customer goes to the broker.
    #[schema(format = Date)]
    until: String,
    broker_name: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Only in an agency. The ids are of members. changed_by_others comes only to who brought the customer, never with the value. repeated comes only to owner and admin, from getContact and updateContact: other contacts with the same CPF or CNPJ. open_request comes only to owner, admin and the broker of the request"
)]
struct ContactOriginDto {
    ownership: OwnershipDto,
    owner_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
    changed_by_others: Vec<ChangedDataDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    repeated: Option<Vec<RepeatedContactDto>>,
    open_request: Option<OpenOwnershipRequestDto>,
}

#[derive(Serialize, ToSchema)]
struct OpenOwnershipRequestDto {
    id: Uuid,
    to: OwnershipDto,
    requested_by_id: Uuid,
    reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    can_answer: bool,
    can_cancel: bool,
}

impl From<OpenOwnershipRequest> for OpenOwnershipRequestDto {
    fn from(request: OpenOwnershipRequest) -> Self {
        Self {
            id: request.id,
            to: request.to.into(),
            requested_by_id: request.requested_by,
            reason: request.reason,
            created_at: request.created_at,
            can_answer: request.can_answer,
            can_cancel: request.can_cancel,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "owner_id is the member who brought the contact; null when it is of the agency. assignee_id is the member in charge"
)]
struct RepeatedContactDto {
    id: Uuid,
    name: String,
    owner_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
}

impl From<RepeatedContact> for RepeatedContactDto {
    fn from(contact: RepeatedContact) -> Self {
        Self {
            id: contact.id,
            name: contact.name,
            owner_id: contact.owner_member_id,
            assignee_id: contact.assignee_member_id,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ChangedDataDto {
    block: DataBlockDto,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

impl From<ContactOrigin> for ContactOriginDto {
    fn from(origin: ContactOrigin) -> Self {
        Self {
            ownership: origin.ownership.into(),
            owner_id: origin.owner_member_id,
            assignee_id: origin.assignee_member_id,
            open_request: origin.open_request.map(Into::into),
            repeated: origin
                .repeated
                .map(|contacts| contacts.into_iter().map(Into::into).collect()),
            changed_by_others: origin
                .changed_by_others
                .into_iter()
                .map(|(block, changed_at)| ChangedDataDto {
                    block: block.into(),
                    changed_at,
                })
                .collect(),
        }
    }
}

pub(crate) fn ending(value: &str) -> Option<String> {
    let length = value.chars().count();
    (length >= MIN_CHARS_TO_SHOW_ENDING)
        .then(|| value.chars().skip(length - ENDING_CHARS).collect())
}

#[derive(Serialize, ToSchema)]
pub struct ContactResponse {
    data: ContactDto,
}

impl From<ContactRecord> for ContactResponse {
    fn from(record: ContactRecord) -> Self {
        let (id, version) = (record.contact.id(), record.contact.version());
        let data = record.contact.data().clone();
        let today = clock::business_date(clock::now());
        Self {
            data: ContactDto {
                id,
                version,
                contact_type: data.contact_type.into(),
                name: data.name,
                whatsapp: data.whatsapp.as_e164().to_string(),
                email: data.email.map(|email| email.address().to_string()),
                document: data.document.map(|document| MaskedContactDocumentDto {
                    r#type: document.document_type().into(),
                    ending: ending(document.number()),
                }),
                rg: data.rg.map(|rg| MaskedRgDto {
                    ending: ending(rg.number()),
                }),
                rg_issuer: data.rg_issuer,
                birth_date: data.birth_date.map(|date| date.to_string()),
                age: data.birth_date.map(|date| birthday::age(date, today)),
                marital_status: data.marital_status.map(Into::into),
                profession: data.profession,
                zip_code: data.address.zip_code,
                street: data.address.street,
                number: data.address.number,
                complement: data.address.complement,
                district: data.address.district,
                city: data.address.city,
                state: data.address.state,
                profiles: data.profiles.into_iter().map(Into::into).collect(),
                labels: record.labels.into_iter().map(Into::into).collect(),
                notes: data.notes,
                first_contact_on: data.first_contact_on.to_string(),
                source: data.source.map(Into::into),
                legal_basis: data.legal_basis.into(),
                external_reference: data.external_reference,
                anonymized_on: record.anonymized_on.map(|date| date.to_string()),
                origin: record.origin.map(Into::into),
                hold: None,
                has_referrals: false,
            },
        }
    }
}

impl ContactResponse {
    pub fn with_hold(mut self, hold: Option<HoldShown>) -> Self {
        self.data.hold = hold.map(|hold| ContactHoldDto {
            until: hold.until.to_string(),
            broker_name: hold.broker_name,
        });
        self
    }

    pub fn with_referrals(mut self, has_referrals: bool) -> Self {
        self.data.has_referrals = has_referrals;
        self
    }
}

#[derive(Serialize, ToSchema)]
struct ContactSummaryDto {
    id: Uuid,
    contact_type: ContactTypeDto,
    name: String,
    whatsapp: String,
    email: Option<String>,
    profiles: Vec<ContactProfileDto>,
    labels: Vec<LabelTagDto>,
    #[schema(format = Date)]
    first_contact_on: String,
}

#[derive(Serialize, ToSchema)]
pub struct ContactListResponse {
    data: Vec<ContactSummaryDto>,
    meta: PageMeta,
    /// Only from listContacts and only when true: the filter referrals is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    has_referrals: bool,
}

impl ContactListResponse {
    pub fn new(contacts: Vec<ContactSummary>, meta: PageMeta) -> Self {
        let data = contacts
            .into_iter()
            .map(|contact| ContactSummaryDto {
                id: contact.id,
                contact_type: contact.contact_type.into(),
                name: contact.name,
                whatsapp: contact.whatsapp.as_e164().to_string(),
                email: contact.email.map(|email| email.address().to_string()),
                profiles: contact.profiles.into_iter().map(Into::into).collect(),
                labels: contact.labels.into_iter().map(Into::into).collect(),
                first_contact_on: contact.first_contact_on.to_string(),
            })
            .collect();
        Self {
            data,
            meta,
            has_referrals: false,
        }
    }

    pub fn with_referrals(mut self, has_referrals: bool) -> Self {
        self.has_referrals = has_referrals;
        self
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ContactMatchReasonDto {
    Whatsapp,
    Email,
    Name,
}

#[derive(Serialize, ToSchema)]
struct ContactMatchDto {
    id: Uuid,
    name: String,
    whatsapp: String,
    email: Option<String>,
    reasons: Vec<ContactMatchReasonDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ContactMatchListResponse {
    data: Vec<ContactMatchDto>,
}

impl From<Vec<ContactMatch>> for ContactMatchListResponse {
    fn from(matches: Vec<ContactMatch>) -> Self {
        let data = matches
            .into_iter()
            .map(|found| ContactMatchDto {
                id: found.id,
                name: found.name,
                whatsapp: found.whatsapp.as_e164().to_string(),
                email: found.email.map(|email| email.address().to_string()),
                reasons: [
                    (found.same_whatsapp, ContactMatchReasonDto::Whatsapp),
                    (found.same_email, ContactMatchReasonDto::Email),
                    (found.same_name, ContactMatchReasonDto::Name),
                ]
                .into_iter()
                .filter_map(|(same, reason)| same.then_some(reason))
                .collect(),
            })
            .collect();
        Self { data }
    }
}

#[derive(Serialize, ToSchema)]
struct BirthdayDto {
    id: Uuid,
    name: String,
    whatsapp: String,
    #[schema(format = Date)]
    birth_date: String,
    #[schema(format = Date)]
    birthday_on: String,
    turns: i32,
}

#[derive(Serialize, ToSchema)]
pub struct BirthdayListResponse {
    data: Vec<BirthdayDto>,
    meta: PageMeta,
}

impl BirthdayListResponse {
    pub fn new(contacts: Vec<BirthdayContact>, meta: PageMeta) -> Self {
        let data = contacts
            .into_iter()
            .map(|contact| BirthdayDto {
                id: contact.id,
                name: contact.name,
                whatsapp: contact.whatsapp.as_e164().to_string(),
                birth_date: contact.birth_date.to_string(),
                birthday_on: contact.on.to_string(),
                turns: contact.on.year() - contact.birth_date.year(),
            })
            .collect();
        Self { data, meta }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListContactsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    #[param(max_length = 200)]
    pub text: Option<String>,
    pub profile: Option<ContactProfileDto>,
    pub label_id: Option<Uuid>,
    pub source: Option<LeadSourceDto>,
    #[param(inline)]
    pub arrival: Option<ArrivalFilterDto>,
    #[param(inline)]
    pub referrals: Option<ReferralFilterDto>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReferralFilterDto {
    Made,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArrivalFilterDto {
    Pending,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListBirthdaysQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    #[param(format = Date)]
    pub from: Option<String>,
    #[param(format = Date)]
    pub to: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "Exactly one of document and document_or_whatsapp")]
pub struct SearchContactsBody {
    document: Option<String>,
    document_or_whatsapp: Option<String>,
    page: Option<u32>,
    per_page: Option<u32>,
}

impl SearchContactsBody {
    pub fn page(&self) -> Result<PageRequest, UseCaseError> {
        PageRequest::new(self.page, self.per_page)
    }

    pub fn term(self) -> Result<IdentityTerm, UseCaseError> {
        match (self.document, self.document_or_whatsapp) {
            (Some(value), None) => Ok(IdentityTerm::Document(value)),
            (None, Some(value)) => Ok(IdentityTerm::DocumentOrWhatsApp(value)),
            _ => Err(UseCaseError::validation(
                "document",
                "Informe só um termo de busca.",
            )),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ContactMatchesBody {
    #[serde(default)]
    #[schema(required = true)]
    name: String,
    #[serde(default)]
    #[schema(required = true)]
    whatsapp: String,
    email: Option<String>,
}

impl TryFrom<ContactMatchesBody> for ListContactMatchesRequest {
    type Error = UseCaseError;

    fn try_from(body: ContactMatchesBody) -> Result<Self, Self::Error> {
        Ok(Self {
            name: body.name,
            whatsapp: WhatsApp::parse(&body.whatsapp)?,
            email: body.email.as_deref().map(Email::parse).transpose()?,
        })
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RevealableFieldDto {
    Document,
    Rg,
}

impl From<RevealableField> for RevealableFieldDto {
    fn from(field: RevealableField) -> Self {
        match field {
            RevealableField::Document => Self::Document,
            RevealableField::Rg => Self::Rg,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RevealContactFieldBody {
    field: RevealableFieldDto,
}

impl From<RevealContactFieldBody> for RevealableField {
    fn from(body: RevealContactFieldBody) -> Self {
        match body.field {
            RevealableFieldDto::Document => Self::Document,
            RevealableFieldDto::Rg => Self::Rg,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct RevealedContactFieldDto {
    pub value: String,
}

#[derive(Serialize, ToSchema)]
pub struct RevealContactFieldResponse {
    pub data: RevealedContactFieldDto,
}

#[derive(Deserialize, ToSchema)]
struct ContactDocumentBody {
    r#type: ContactDocumentTypeDto,
    #[serde(default)]
    value: String,
}

fn document(body: ContactDocumentBody) -> Result<Document, UseCaseError> {
    let document_type = match body.r#type {
        ContactDocumentTypeDto::Cpf => DocumentType::Cpf,
        ContactDocumentTypeDto::Cnpj => DocumentType::Cnpj,
    };
    Document::parse(document_type, &body.value)
}

fn date(field: &str, value: String) -> Result<Date, UseCaseError> {
    Date::parse(&value, format_description!("[year]-[month]-[day]"))
        .map_err(|_| UseCaseError::validation(field, "Informe uma data válida."))
}

fn chosen<T>(field: &str, value: Option<Option<T>>) -> Result<Option<T>, UseCaseError> {
    match value {
        Some(None) => Err(UseCaseError::validation(field, "Escolha uma opção.")),
        value => Ok(value.flatten()),
    }
}

fn parsed<A, B>(
    value: Option<Option<A>>,
    parse: impl Fn(A) -> Result<B, UseCaseError>,
) -> Result<Option<Option<B>>, UseCaseError> {
    value.map(|value| value.map(parse).transpose()).transpose()
}

macro_rules! contact_body {
    ($description:literal, $body:ident { $($first:tt)* }) => {
        #[derive(Deserialize, ToSchema)]
        #[schema(description = $description)]
        pub struct $body {
            $($first)*
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<ContactTypeDto>)]
            contact_type: Option<Option<ContactTypeDto>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            email: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<ContactDocumentBody>)]
            document: Option<Option<ContactDocumentBody>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            rg: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            rg_issuer: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>, format = Date)]
            birth_date: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<MaritalStatusDto>)]
            marital_status: Option<Option<MaritalStatusDto>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            profession: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            zip_code: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            street: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            number: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            complement: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            district: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            city: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            state: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<Vec<ContactProfileDto>>)]
            profiles: Option<Option<Vec<ContactProfileDto>>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            notes: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>, format = Date)]
            first_contact_on: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<LeadSourceDto>)]
            source: Option<Option<LeadSourceDto>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<LegalBasisDto>)]
            legal_basis: Option<Option<LegalBasisDto>>,
        }

        impl $body {
            pub fn details(self) -> Result<ContactChanges, UseCaseError> {
                Ok(ContactChanges {
                    name: None,
                    whatsapp: None,
                    contact_type: chosen("contact_type", self.contact_type)?.map(Into::into),
                    email: parsed(self.email, |value| Email::parse(&value))?,
                    document: parsed(self.document, document)?,
                    rg: parsed(self.rg, |value| Rg::parse(&value))?,
                    rg_issuer: self.rg_issuer,
                    birth_date: parsed(self.birth_date, |value| date("birth_date", value))?,
                    marital_status: self.marital_status.map(|value| value.map(Into::into)),
                    profession: self.profession,
                    zip_code: self.zip_code,
                    street: self.street,
                    number: self.number,
                    complement: self.complement,
                    district: self.district,
                    city: self.city,
                    state: self.state,
                    profiles: self.profiles.map(|value| {
                        value.unwrap_or_default().into_iter().map(Into::into).collect()
                    }),
                    notes: self.notes,
                    first_contact_on: chosen("first_contact_on", self.first_contact_on)?
                        .map(|value| date("first_contact_on", value))
                        .transpose()?,
                    source: self.source.map(|value| value.map(Into::into)),
                    legal_basis: chosen("legal_basis", self.legal_basis)?.map(Into::into),
                })
            }
        }
    };
}

contact_body!(
    "Only name and whatsapp are required, and ownership in an agency, where it says who brought the customer. document, rg and rg_issuer need customer:document",
    RegisterContactBody {
        #[serde(default)]
        #[schema(required = true)]
        pub name: String,
        #[serde(default)]
        #[schema(required = true)]
        pub whatsapp: String,
        pub ownership: Option<ChosenOwnershipDto>,
    }
);

contact_body!(
    "Omit a field to keep the saved value, send null to clear it. document, rg and rg_issuer need customer:document",
    UpdateContactBody {
        pub version: i64,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<String>)]
        name: Option<Option<String>>,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<String>)]
        whatsapp: Option<Option<String>>,
    }
);

impl UpdateContactBody {
    pub fn changes(mut self) -> Result<ContactChanges, UseCaseError> {
        let name = self.name.take().map(Option::unwrap_or_default);
        let whatsapp = self.whatsapp.take().map(Option::unwrap_or_default);
        Ok(ContactChanges {
            name,
            whatsapp: whatsapp.as_deref().map(WhatsApp::parse).transpose()?,
            ..self.details()?
        })
    }
}
