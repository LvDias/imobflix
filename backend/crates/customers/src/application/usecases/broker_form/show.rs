use std::sync::Arc;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::LeadForm;

pub struct ShowBrokerFormRequest {
    pub workspace_id: Uuid,
}

/// What the visitor reads, and the number that proves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownBrokerForm {
    pub consent_text: String,
    pub consent_version: i32,
    pub notice: Option<String>,
    pub policy_url: Option<String>,
    pub policy_name: Option<String>,
}

impl From<LeadForm> for ShownBrokerForm {
    fn from(form: LeadForm) -> Self {
        let data = form.data().clone();
        Self {
            consent_text: data.consent_text,
            consent_version: form.consent_version(),
            notice: data.notice,
            policy_url: data.policy_url,
            policy_name: data.policy_name,
        }
    }
}

pub struct ShowBrokerFormResponse {
    /// `None` when it was never saved or is off.
    pub data: Option<ShownBrokerForm>,
}

/// Without an `Actor`: the gate of the site is of who calls.
pub struct ShowBrokerFormUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
}

impl ShowBrokerFormUseCase {
    pub fn new(lead_form_repository: Arc<dyn LeadFormRepository>) -> Self {
        Self {
            lead_form_repository,
        }
    }

    pub async fn handle(
        &self,
        request: ShowBrokerFormRequest,
    ) -> Result<ShowBrokerFormResponse, UseCaseError> {
        let form = self
            .lead_form_repository
            .find_of_broker_site(request.workspace_id)
            .await?
            .filter(|form| form.data().is_active);
        Ok(ShowBrokerFormResponse {
            data: form.map(Into::into),
        })
    }
}
