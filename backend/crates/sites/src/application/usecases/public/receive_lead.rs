use std::fmt;
use std::sync::Arc;

use shared_kernel::{ClientIp, UseCaseError};
use uuid::Uuid;

use crate::application::door::{PublicDoor, no_site};
use crate::application::ports::{
    InterestProperty, LeadInterest, Purpose, SiteForm, SiteLead, SiteListings,
};
use crate::enterprise::value_objects::listing_code::number_at_the_end;

#[derive(Clone, Default)]
pub struct LeadFields {
    pub submission_id: Uuid,
    pub name: Option<String>,
    pub whatsapp: Option<String>,
    pub email: Option<String>,
    pub message: Option<String>,
    pub property_code: Option<String>,
    pub property_purpose: Option<Purpose>,
    pub page_url: Option<String>,
    pub consent: Option<bool>,
    pub consent_version: Option<i32>,
    pub trap: Option<String>,
}

/// Never what the person wrote.
impl fmt::Debug for LeadFields {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lead = formatter.debug_struct("LeadFields");
        lead.field("submission_id", &self.submission_id)
            .finish_non_exhaustive()
    }
}

pub struct ReceiveLeadUseCase {
    door: PublicDoor,
    forms: Arc<dyn SiteForm>,
    listings: Arc<dyn SiteListings>,
}

impl ReceiveLeadUseCase {
    pub fn new(
        door: PublicDoor,
        forms: Arc<dyn SiteForm>,
        listings: Arc<dyn SiteListings>,
    ) -> Self {
        Self {
            door,
            forms,
            listings,
        }
    }

    /// `fields` is only read once the site is known to be open, so that a closed one always answers the same.
    pub async fn handle(
        &self,
        address: &str,
        client: ClientIp,
        fields: impl FnOnce() -> Result<LeadFields, UseCaseError> + Send,
    ) -> Result<(), UseCaseError> {
        let open = self.door.by_address(address).await?;
        if open.form.is_none() {
            return Err(no_site());
        }
        let workspace_id = open.site.workspace_id;
        let fields = fields()?;
        let interest = self
            .interest(workspace_id, fields.property_code, fields.property_purpose)
            .await?;
        let page_url = fields.page_url.unwrap_or_default();
        let page_url = page_url.split(['?', '#']).next().unwrap_or_default();
        let lead = SiteLead {
            submission_id: fields.submission_id,
            name: fields.name.unwrap_or_default(),
            whatsapp: fields.whatsapp.unwrap_or_default(),
            email: fields.email,
            message: fields.message,
            interest,
            page_url: page_url.to_string(),
            consent: fields.consent.unwrap_or_default(),
            consent_version: fields.consent_version,
            trap: fields.trap,
        };
        self.forms.receive(workspace_id, lead, client).await
    }

    /// Something that is not a code is as if it had not come: a visitor never types it.
    async fn interest(
        &self,
        workspace_id: Uuid,
        code: Option<String>,
        asked: Option<Purpose>,
    ) -> Result<Option<LeadInterest>, UseCaseError> {
        let Some(code_number) = code.as_deref().and_then(number_at_the_end) else {
            return Ok(None);
        };
        let listing = self.listings.find(workspace_id, code_number).await?;
        let property = listing.and_then(|listing| {
            let card = listing.card;
            let is_open = |purpose: &Purpose| match purpose {
                Purpose::Sale => card.sale.is_some(),
                Purpose::Rent => card.rent.is_some(),
            };
            let purpose = match asked {
                Some(asked) => Some(asked).filter(is_open),
                None => [Purpose::Sale, Purpose::Rent].into_iter().find(is_open),
            };
            purpose.map(|purpose| InterestProperty {
                property_id: card.property_id,
                title: card.title.clone(),
                purpose,
            })
        });
        Ok(Some(LeadInterest {
            code_number,
            property,
        }))
    }
}
