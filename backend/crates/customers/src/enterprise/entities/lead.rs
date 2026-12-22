use std::fmt;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::text::{self, LONG, SHORT};
use crate::enterprise::value_objects::{LeadIntent, LeadSource};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Utm {
    pub source: Option<String>,
    pub medium: Option<String>,
    pub campaign: Option<String>,
    pub term: Option<String>,
    pub content: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct LeadData {
    pub contact_id: Uuid,
    pub deal_id: Uuid,
    pub intent: LeadIntent,
    pub source: Option<LeadSource>,
    pub campaign: Option<String>,
    pub utm: Utm,
    pub property_of_interest: Option<String>,
    pub down_payment_cents: Option<i64>,
    pub desired_installment_cents: Option<i64>,
    pub message: Option<String>,
    pub received_at: OffsetDateTime,
    pub external_reference: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Lead {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    data: LeadData,
}

impl LeadData {
    fn validated(self) -> Result<Self, UseCaseError> {
        let utm = Utm {
            source: text::line("utm_source", self.utm.source, SHORT)?,
            medium: text::line("utm_medium", self.utm.medium, SHORT)?,
            campaign: text::line("utm_campaign", self.utm.campaign, SHORT)?,
            term: text::line("utm_term", self.utm.term, SHORT)?,
            content: text::line("utm_content", self.utm.content, SHORT)?,
        };
        Ok(Self {
            campaign: text::line("campaign", self.campaign, SHORT)?,
            property_of_interest: text::line(
                "property_of_interest",
                self.property_of_interest,
                text::TITLE,
            )?,
            down_payment_cents: text::cents("down_payment_cents", self.down_payment_cents)?,
            desired_installment_cents: text::cents(
                "desired_installment_cents",
                self.desired_installment_cents,
            )?,
            message: text::paragraph("message", self.message, LONG)?,
            external_reference: text::line("external_reference", self.external_reference, SHORT)?,
            utm,
            ..self
        })
    }
}

impl Lead {
    pub fn new(workspace_id: Uuid, data: LeadData) -> Result<Self, UseCaseError> {
        Ok(Self::restore(
            Uuid::now_v7(),
            workspace_id,
            1,
            data.validated()?,
        ))
    }

    pub fn restore(id: Uuid, workspace_id: Uuid, version: i64, data: LeadData) -> Self {
        Self {
            id,
            workspace_id,
            version,
            data,
        }
    }

    pub fn updated(&self, data: LeadData) -> Result<Self, UseCaseError> {
        Ok(Self {
            data: data.validated()?,
            version: self.version + 1,
            ..self.clone()
        })
    }

    pub fn attached_to(&self, contact_id: Uuid, deal_id: Uuid) -> Self {
        let mut attached = self.clone();
        attached.data.contact_id = contact_id;
        attached.data.deal_id = deal_id;
        attached
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn data(&self) -> &LeadData {
        &self.data
    }
}

impl fmt::Debug for Lead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Lead({}, ..)", self.id)
    }
}
