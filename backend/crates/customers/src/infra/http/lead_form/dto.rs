use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::ContactConsent;
use crate::application::usecases::lead_form::receive::SiteLeadFields;
use crate::application::usecases::lead_form::register::RegisterLeadFormRequest;
use crate::application::usecases::lead_form::update::LeadFormChanges;
use crate::enterprise::entities::{LeadForm, Utm};
use crate::infra::http::options::LeadIntentDto;

#[derive(Serialize, ToSchema)]
pub struct LeadFormDto {
    id: Uuid,
    version: i64,
    key: Uuid,
    name: String,
    intent: LeadIntentDto,
    #[schema(example = json!(["https://www.exemplo.com.br"]))]
    sites: Vec<String>,
    is_active: bool,
    consent_text: String,
    consent_version: i32,
}

impl From<LeadForm> for LeadFormDto {
    fn from(form: LeadForm) -> Self {
        let data = form.data();
        Self {
            id: form.id(),
            version: form.version(),
            key: form.key(),
            name: data.name.clone(),
            intent: data.intent.into(),
            sites: data
                .sites
                .iter()
                .map(|site| site.origin().to_string())
                .collect(),
            is_active: data.is_active,
            consent_text: data.consent_text.clone(),
            consent_version: form.consent_version(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LeadFormResponse {
    data: LeadFormDto,
}

impl From<LeadForm> for LeadFormResponse {
    fn from(form: LeadForm) -> Self {
        Self { data: form.into() }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LeadFormListResponse {
    pub data: Vec<LeadFormDto>,
    pub meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateLeadFormBody {
    #[schema(max_length = 120)]
    name: String,
    intent: LeadIntentDto,
    #[schema(min_items = 1, max_items = 10)]
    sites: Vec<String>,
    #[schema(max_length = 2000)]
    consent_text: String,
}

impl From<CreateLeadFormBody> for RegisterLeadFormRequest {
    fn from(body: CreateLeadFormBody) -> Self {
        Self {
            name: body.name,
            intent: body.intent.into(),
            sites: body.sites,
            consent_text: body.consent_text,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "Every field but version: omit to keep the saved value")]
pub struct UpdateLeadFormBody {
    pub version: i64,
    #[schema(max_length = 120)]
    name: Option<String>,
    intent: Option<LeadIntentDto>,
    #[schema(min_items = 1, max_items = 10)]
    sites: Option<Vec<String>>,
    #[schema(max_length = 2000)]
    consent_text: Option<String>,
    is_active: Option<bool>,
}

impl From<UpdateLeadFormBody> for LeadFormChanges {
    fn from(body: UpdateLeadFormBody) -> Self {
        Self {
            name: body.name,
            intent: body.intent.map(Into::into),
            sites: body.sites,
            consent_text: body.consent_text,
            is_active: body.is_active,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ReplaceLeadFormKeyBody {
    pub version: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "submission_id is new for each filled form and the same when the site tries again. page_url is on the site that sends, and its query is dropped. website is the trap field: a person never sees it, so it must arrive empty"
)]
pub struct SiteLeadBody {
    submission_id: Uuid,
    #[schema(max_length = 120)]
    name: Option<String>,
    whatsapp: Option<String>,
    email: Option<String>,
    #[schema(max_length = 2000)]
    message: Option<String>,
    #[schema(max_length = 200)]
    property_of_interest: Option<String>,
    #[schema(minimum = 0)]
    down_payment_cents: Option<i64>,
    #[schema(minimum = 0)]
    desired_installment_cents: Option<i64>,
    campaign: Option<String>,
    utm_source: Option<String>,
    utm_medium: Option<String>,
    utm_campaign: Option<String>,
    utm_term: Option<String>,
    utm_content: Option<String>,
    page_url: Option<String>,
    consent: Option<bool>,
    consent_version: Option<i32>,
    website: Option<String>,
}

impl From<SiteLeadBody> for SiteLeadFields {
    fn from(body: SiteLeadBody) -> Self {
        Self {
            submission_id: body.submission_id,
            name: body.name.unwrap_or_default(),
            whatsapp: body.whatsapp.unwrap_or_default(),
            email: body.email,
            message: body.message,
            property_of_interest: body.property_of_interest,
            down_payment_cents: body.down_payment_cents,
            desired_installment_cents: body.desired_installment_cents,
            campaign: body.campaign,
            utm: Utm {
                source: body.utm_source,
                medium: body.utm_medium,
                campaign: body.utm_campaign,
                term: body.utm_term,
                content: body.utm_content,
            },
            page_url: body.page_url.unwrap_or_default(),
            consent: body.consent.unwrap_or_default(),
            consent_version: body.consent_version.unwrap_or_default(),
            trap: body.website,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ReceivedDto {
    received: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SiteLeadResponse {
    data: ReceivedDto,
}

impl SiteLeadResponse {
    pub fn received() -> Self {
        Self {
            data: ReceivedDto { received: true },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ContactConsentDto {
    #[serde(with = "time::serde::rfc3339")]
    accepted_at: OffsetDateTime,
    page_url: Option<String>,
    form_name: String,
    text: String,
}

impl From<ContactConsent> for ContactConsentDto {
    fn from(consent: ContactConsent) -> Self {
        Self {
            accepted_at: consent.accepted_at,
            page_url: consent.page_url,
            form_name: consent.form_name,
            text: consent.text,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ContactConsentListResponse {
    pub data: Vec<ContactConsentDto>,
    pub meta: PageMeta,
}
