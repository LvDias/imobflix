use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::LeadForm;

/// What the broker edits. The key of the form is never here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrokerFormSettings {
    /// Zero while it was never saved: without a text, and off.
    pub version: i64,
    pub is_active: bool,
    pub consent_text: Option<String>,
    pub consent_version: Option<i32>,
    pub notice: Option<String>,
    pub policy_url: Option<String>,
}

impl From<LeadForm> for BrokerFormSettings {
    fn from(form: LeadForm) -> Self {
        let data = form.data().clone();
        Self {
            version: form.version(),
            is_active: data.is_active,
            consent_text: Some(data.consent_text),
            consent_version: Some(form.consent_version()),
            notice: data.notice,
            policy_url: data.policy_url,
        }
    }
}

pub struct GetBrokerFormResponse {
    pub data: BrokerFormSettings,
}

pub struct GetBrokerFormUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
}

impl GetBrokerFormUseCase {
    pub fn new(lead_form_repository: Arc<dyn LeadFormRepository>) -> Self {
        Self {
            lead_form_repository,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<GetBrokerFormResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let form = self
            .lead_form_repository
            .find_of_broker_site(actor.workspace_id())
            .await?;
        Ok(GetBrokerFormResponse {
            data: form.map_or_else(BrokerFormSettings::default, Into::into),
        })
    }
}
