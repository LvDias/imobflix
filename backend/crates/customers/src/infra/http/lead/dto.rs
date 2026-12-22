use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::lead::update::LeadChanges;
use crate::enterprise::entities::Lead;
use crate::infra::http::options::{LeadIntentDto, LeadSourceDto, sent};

#[derive(Serialize, ToSchema)]
pub struct LeadResponse {
    pub data: LeadDto,
}

#[derive(Serialize, ToSchema)]
pub struct LeadDto {
    id: Uuid,
    version: i64,
    contact_id: Uuid,
    deal_id: Uuid,
    intent: LeadIntentDto,
    source: Option<LeadSourceDto>,
    campaign: Option<String>,
    utm_source: Option<String>,
    utm_medium: Option<String>,
    utm_campaign: Option<String>,
    utm_term: Option<String>,
    utm_content: Option<String>,
    property_of_interest: Option<String>,
    down_payment_cents: Option<i64>,
    desired_installment_cents: Option<i64>,
    message: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    received_at: OffsetDateTime,
    external_reference: Option<String>,
}

impl From<Lead> for LeadDto {
    fn from(lead: Lead) -> Self {
        let data = lead.data().clone();
        Self {
            id: lead.id(),
            version: lead.version(),
            contact_id: data.contact_id,
            deal_id: data.deal_id,
            intent: data.intent.into(),
            source: data.source.map(Into::into),
            campaign: data.campaign,
            utm_source: data.utm.source,
            utm_medium: data.utm.medium,
            utm_campaign: data.utm.campaign,
            utm_term: data.utm.term,
            utm_content: data.utm.content,
            property_of_interest: data.property_of_interest,
            down_payment_cents: data.down_payment_cents,
            desired_installment_cents: data.desired_installment_cents,
            message: data.message,
            received_at: data.received_at,
            external_reference: data.external_reference,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "Every field but version: omit to keep the saved value, null to clear it")]
pub struct UpdateLeadBody {
    pub version: i64,
    intent: Option<LeadIntentDto>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<LeadSourceDto>)]
    source: Option<Option<LeadSourceDto>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    campaign: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    utm_source: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    utm_medium: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    utm_campaign: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    utm_term: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    utm_content: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    property_of_interest: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<i64>, minimum = 0)]
    down_payment_cents: Option<Option<i64>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<i64>, minimum = 0)]
    desired_installment_cents: Option<Option<i64>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    message: Option<Option<String>>,
}

impl From<UpdateLeadBody> for LeadChanges {
    fn from(body: UpdateLeadBody) -> Self {
        Self {
            intent: body.intent.map(Into::into),
            source: body.source.map(|source| source.map(Into::into)),
            campaign: body.campaign,
            utm_source: body.utm_source,
            utm_medium: body.utm_medium,
            utm_campaign: body.utm_campaign,
            utm_term: body.utm_term,
            utm_content: body.utm_content,
            property_of_interest: body.property_of_interest,
            down_payment_cents: body.down_payment_cents,
            desired_installment_cents: body.desired_installment_cents,
            message: body.message,
        }
    }
}
