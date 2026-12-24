use async_trait::async_trait;
use shared_kernel::{Actor, AuditAction, OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::NewCard;
use crate::application::audit::{contact_event, deal_event, lead_event};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, Deal, DealData, DealParty, Lead, Property};
use crate::enterprise::value_objects::{LeadIntent, Origin, PartyRole};

pub struct SiteSubmission {
    pub id: Uuid,
    pub form_id: Uuid,
    pub form_name: String,
    pub consent_version: Option<i32>,
    pub page_url: String,
}

pub struct SiteLead {
    pub owner: Actor,
    pub is_in_agency: bool,
    pub contact: Contact,
    pub lead: Lead,
    pub submission: SiteSubmission,
}

pub enum Arrival {
    NewCard {
        card: Box<NewCard>,
        possible_duplicate: bool,
    },
    Joined(Box<Lead>),
}

pub struct ContactConsent {
    pub accepted_at: OffsetDateTime,
    pub page_url: Option<String>,
    pub form_name: String,
    pub consent_version: Option<i32>,
    pub text: Option<String>,
    pub notice: Option<String>,
    pub policy_url: Option<String>,
    pub policy_name: Option<String>,
}

impl SiteLead {
    pub fn arrive(
        &self,
        stage_id: Uuid,
        same_whatsapp: &[Uuid],
        open_deal: Option<Uuid>,
    ) -> Result<Arrival, UseCaseError> {
        let (contact_id, contact) = match same_whatsapp {
            [id] => (*id, None),
            _ => (self.contact.id(), Some(self.contact.clone())),
        };
        if let (None, Some(deal_id)) = (&contact, open_deal) {
            return Ok(Arrival::Joined(Box::new(
                self.lead.attached_to(contact_id, deal_id),
            )));
        }
        let role = match self.lead.data().intent {
            LeadIntent::Buy => PartyRole::Buyer,
            LeadIntent::Sell => PartyRole::Seller,
        };
        let deal = Deal::new(
            self.contact.workspace_id(),
            DealData {
                stage_id,
                position: 0,
                property: Property::default(),
                value_cents: None,
                fee: None,
                contract_url: None,
                ending: None,
                description: None,
                due_on: None,
                assignees: vec![self.owner.user_id()],
                parties: vec![DealParty { contact_id, role }],
                external_reference: None,
            },
        )?;
        Ok(Arrival::NewCard {
            possible_duplicate: same_whatsapp.len() > 1,
            card: Box::new(NewCard {
                contact,
                origin: self.is_in_agency.then_some(Origin::SiteForm),
                lead: self.lead.attached_to(contact_id, deal.id()),
                deal,
                property: None,
            }),
        })
    }
}

impl Arrival {
    pub fn lead(&self) -> &Lead {
        match self {
            Self::NewCard { card, .. } => &card.lead,
            Self::Joined(lead) => lead,
        }
    }

    pub fn events(&self, actor: &Actor) -> Result<Vec<OutboxEvent>, UseCaseError> {
        let created = AuditAction::Created;
        let mut events = Vec::new();
        if let Self::NewCard { card, .. } = self {
            if let Some(contact) = &card.contact {
                events.push(contact_event(actor, created, None, contact)?);
            }
            events.push(deal_event(actor, created, None, &card.deal)?);
        }
        events.push(lead_event(actor, created, None, self.lead())?);
        Ok(events)
    }
}

#[async_trait]
pub trait SiteLeadRepository: Send + Sync {
    async fn is_stored(
        &self,
        workspace_id: Uuid,
        form_id: Uuid,
        submission_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    async fn receive(&self, lead: &SiteLead) -> Result<(), UseCaseError>;

    async fn dismiss_duplicate(
        &self,
        scope: Scope,
        deal_id: Uuid,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn list_consents(
        &self,
        scope: Scope,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<ContactConsent>, u64), UseCaseError>;
}
