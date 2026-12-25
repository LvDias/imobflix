use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::OwnerContact;
use crate::application::repositories::traits::{AuthorizationChange, AuthorizationNotice};
use crate::application::usecases::authorization::{AuthorizationForm, AuthorizationView};
use crate::enterprise::entities::{Fee, SignedFile, Situation, Terms, is_urgent};
use crate::infra::http::options::{
    PropertyAuthorizationEventKindDto, PropertyAuthorizationFieldDto,
    PropertyAuthorizationStandingDto, PropertyPriceKindDto, PropertyPurposeDto,
};
use crate::infra::http::property::dto::PropertyAuthorDto;

pub fn date(field: &str, value: &str) -> Result<Date, UseCaseError> {
    Date::parse(value, format_description!("[year]-[month]-[day]"))
        .map_err(|_| UseCaseError::validation(field, "Informe uma data válida."))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RegisterPropertyAuthorizationQuery {
    /// Repeating it gives the authorization already registered.
    pub action_id: Uuid,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "signer_ids: from 1 to 10 owners of the property. One of ends_on and has_no_end has to be chosen. exclusive_until only when is_exclusive. At most one of fee_cents and fee_percentage. In an agency, who appears without contact_id is sent back by their reference in the same place, and only where the property already names them."
)]
pub struct PropertyAuthorizationTerms {
    purpose: PropertyPurposeDto,
    signer_ids: Vec<Uuid>,
    #[schema(max_length = 120)]
    given_to: String,
    is_exclusive: bool,
    #[schema(format = Date)]
    exclusive_until: Option<String>,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[serde(default)]
    has_no_end: bool,
    fee_cents: Option<i64>,
    #[schema(example = "2.6")]
    fee_percentage: Option<String>,
}

impl PropertyAuthorizationTerms {
    pub fn form(self) -> Result<AuthorizationForm, UseCaseError> {
        let optional =
            |field: &str, value: Option<String>| value.map(|value| date(field, &value)).transpose();
        if self.ends_on.is_some() == self.has_no_end {
            return Err(UseCaseError::validation(
                "ends_on",
                "Escolha a data do fim ou Prazo indeterminado.",
            ));
        }
        let fee = match (self.fee_cents, self.fee_percentage) {
            (None, None) => None,
            (Some(cents), None) => Some(Fee::amount(cents)?),
            (None, Some(percentage)) => Some(Fee::percentage(&percentage)?),
            (Some(_), Some(_)) => {
                return Err(UseCaseError::validation(
                    "fee",
                    "Informe um valor ou uma porcentagem.",
                ));
            }
        };
        Ok(AuthorizationForm {
            terms: Terms {
                purpose: self.purpose.into(),
                given_to: self.given_to,
                is_exclusive: self.is_exclusive,
                exclusive_until: optional("exclusive_until", self.exclusive_until)?,
                starts_on: date("starts_on", &self.starts_on)?,
                ends_on: optional("ends_on", self.ends_on)?,
                fee,
            },
            signer_ids: self.signer_ids,
        })
    }
}

#[derive(ToSchema)]
#[schema(
    description = "terms is JSON. file is the signed authorization, which may come later: PDF, JPG, PNG or WebP up to 20 MB"
)]
#[allow(dead_code)]
pub struct RegisterPropertyAuthorizationForm {
    terms: PropertyAuthorizationTerms,
    #[schema(value_type = Option<String>, format = Binary)]
    file: Option<Vec<u8>>,
}

#[derive(Deserialize, ToSchema)]
pub struct CorrectPropertyAuthorizationBody {
    pub version: i64,
    pub terms: PropertyAuthorizationTerms,
}

#[derive(Deserialize, ToSchema)]
pub struct EndPropertyAuthorizationBody {
    pub version: i64,
    #[schema(format = Date)]
    pub last_day: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SendPropertyAuthorizationFileQuery {
    pub version: i64,
    /// Whether the person confirmed that the current file is erased.
    #[serde(default)]
    #[param(required = false)]
    pub replaces_file: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "is_removed: the customer was taken out of the list of customers, and their page does not open. For the customer of another broker, whom who captures the property reads only by name and whatsapp, contact_id is null and reference comes: it is of this person, in this property, for this reader, and finds nobody anywhere else, and only then whatsapp comes too"
)]
struct PropertyAuthorizationSignerDto {
    contact_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<Uuid>,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    whatsapp: Option<String>,
    is_removed: bool,
}

impl From<OwnerContact> for PropertyAuthorizationSignerDto {
    fn from(contact: OwnerContact) -> Self {
        Self {
            contact_id: contact.seen_id(),
            reference: contact.reference,
            whatsapp: contact.unseen_whatsapp(),
            name: contact.name,

            is_removed: contact.is_removed,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyAuthorizationFileDto {
    file_name: String,
    content_type: &'static str,
    size_bytes: i64,
    #[serde(with = "time::serde::rfc3339")]
    sent_at: OffsetDateTime,
}

impl From<&SignedFile> for PropertyAuthorizationFileDto {
    fn from(file: &SignedFile) -> Self {
        Self {
            file_name: file.file_name.clone(),
            content_type: file.file_type.as_str(),
            size_bytes: file.size_bytes,
            sent_at: file.sent_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "ends_on is null when it has no end, and ended_on is the last day when it was ended by hand. removed_signers: how many of the people who gave it were anonymized. is_changeable: false once another one took its place, when only the signed file can still be sent or replaced, which standing only says while it would still be in force"
)]
pub struct PropertyAuthorizationDto {
    id: Uuid,
    version: i64,
    standing: PropertyAuthorizationStandingDto,
    is_changeable: bool,
    purpose: PropertyPurposeDto,
    signers: Vec<PropertyAuthorizationSignerDto>,
    removed_signers: i16,
    given_to: String,
    is_exclusive: bool,
    #[schema(format = Date)]
    exclusive_until: Option<String>,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[schema(format = Date)]
    ended_on: Option<String>,
    fee_cents: Option<i64>,
    fee_percentage: Option<String>,
    file: Option<PropertyAuthorizationFileDto>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<AuthorizationView> for PropertyAuthorizationDto {
    fn from(view: AuthorizationView) -> Self {
        let record = view.authorization.record();
        let terms = &record.terms;
        let text = |date: Option<Date>| date.map(|date| date.to_string());
        let (fee_cents, fee_percentage) = match terms.fee {
            Some(Fee::Amount(cents)) => (Some(cents), None),
            Some(Fee::Percentage(percentage)) => (None, Some(percentage.to_string())),
            None => (None, None),
        };
        Self {
            id: record.id,
            version: record.version,
            standing: view.standing.into(),
            is_changeable: view.is_changeable,
            purpose: terms.purpose.into(),
            signers: view.signers.into_iter().map(Into::into).collect(),
            removed_signers: record.anonymized_signers,
            given_to: terms.given_to.clone(),
            is_exclusive: terms.is_exclusive,
            exclusive_until: text(terms.exclusive_until),
            starts_on: terms.starts_on.to_string(),
            ends_on: text(terms.ends_on),
            ended_on: text(record.ended_on),
            fee_cents,
            fee_percentage,
            file: record.file.as_ref().map(Into::into),
            created_at: record.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyAuthorizationResponse {
    data: PropertyAuthorizationDto,
}

impl From<AuthorizationView> for PropertyAuthorizationResponse {
    fn from(view: AuthorizationView) -> Self {
        Self { data: view.into() }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyAuthorizationListResponse {
    data: Vec<PropertyAuthorizationDto>,
}

impl From<Vec<AuthorizationView>> for PropertyAuthorizationListResponse {
    fn from(views: Vec<AuthorizationView>) -> Self {
        Self {
            data: views.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "One for each purpose of the property. Without a standing there is no authorization. last_day is null when it has no end"
)]
struct PropertyAuthorizationSituationDto {
    purpose: PropertyPriceKindDto,
    standing: Option<PropertyAuthorizationStandingDto>,
    #[schema(format = Date)]
    starts_on: Option<String>,
    #[schema(format = Date)]
    last_day: Option<String>,
}

impl From<Situation> for PropertyAuthorizationSituationDto {
    fn from(situation: Situation) -> Self {
        Self {
            purpose: situation.kind.into(),
            standing: situation.standing.map(Into::into),
            starts_on: situation.starts_on.map(|date| date.to_string()),
            last_day: situation.last_day.map(|date| date.to_string()),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyAuthorizationSituationResponse {
    data: Vec<PropertyAuthorizationSituationDto>,
}

impl From<Vec<Situation>> for PropertyAuthorizationSituationResponse {
    fn from(situations: Vec<Situation>) -> Self {
        Self {
            data: situations.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "fields only with corrected, and never with their values. changed_by is null when the person left the account, or when it was before the property arrived"
)]
struct PropertyAuthorizationChangeDto {
    kind: PropertyAuthorizationEventKindDto,
    fields: Vec<PropertyAuthorizationFieldDto>,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyAuthorizationChangeListResponse {
    data: Vec<PropertyAuthorizationChangeDto>,
    meta: PageMeta,
}

impl PropertyAuthorizationChangeListResponse {
    pub fn new(changes: Vec<(AuthorizationChange, Option<String>)>, meta: PageMeta) -> Self {
        let dto = |(change, name): (AuthorizationChange, Option<String>)| {
            PropertyAuthorizationChangeDto {
                kind: change.event.kind.into(),
                fields: change.event.fields.into_iter().map(Into::into).collect(),
                changed_by: name.map(|name| PropertyAuthorDto { name }),
                changed_at: change.occurred_at,
            }
        };
        Self {
            data: changes.into_iter().map(dto).collect(),
            meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "purposes: what the authorization that ends counts for. is_urgent: in the last 7 days, and after ends_on, which is still in force"
)]
struct PropertyAuthorizationNoticeDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    purposes: Vec<PropertyPriceKindDto>,
    #[schema(format = Date)]
    ends_on: String,
    has_ended: bool,
    is_urgent: bool,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyAuthorizationNoticeListResponse {
    data: Vec<PropertyAuthorizationNoticeDto>,
    meta: PageMeta,
}

impl PropertyAuthorizationNoticeListResponse {
    pub fn new(notices: Vec<AuthorizationNotice>, today: Date, meta: PageMeta) -> Self {
        let dto = |notice: AuthorizationNotice| PropertyAuthorizationNoticeDto {
            property_id: notice.property_id,
            code: notice.code,
            title: notice.title,
            purposes: notice.kinds.into_iter().map(Into::into).collect(),
            ends_on: notice.ends_on.to_string(),
            has_ended: notice.ends_on < today,
            is_urgent: is_urgent(notice.ends_on, today),
        };
        Self {
            data: notices.into_iter().map(dto).collect(),
            meta,
        }
    }
}
