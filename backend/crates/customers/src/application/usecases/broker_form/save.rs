use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};

use super::FORM_NAME;
use super::get::BrokerFormSettings;
use crate::application::audit::lead_form_event;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::{BROKER_SITE_NOTICE, LeadForm, LeadFormData};
use crate::enterprise::value_objects::{LeadIntent, SiteAddress};

pub struct SaveBrokerFormRequest {
    /// Zero to create it.
    pub version: i64,
    pub is_active: bool,
    pub consent_text: String,
    pub policy_url: Option<String>,
}

pub struct SaveBrokerFormResponse {
    pub data: BrokerFormSettings,
}

pub struct SaveBrokerFormUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
    members: Arc<dyn MemberDirectory>,
    site: SiteAddress,
}

impl SaveBrokerFormUseCase {
    pub fn new(
        lead_form_repository: Arc<dyn LeadFormRepository>,
        members: Arc<dyn MemberDirectory>,
        site: SiteAddress,
    ) -> Self {
        Self {
            lead_form_repository,
            members,
            site,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SaveBrokerFormRequest,
    ) -> Result<SaveBrokerFormResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let workspace_id = actor.workspace_id();
        let before = self
            .lead_form_repository
            .find_of_broker_site(workspace_id)
            .await?;
        if before.as_ref().map_or(0, LeadForm::version) != request.version {
            return Err(UseCaseError::Conflict("lead_form".into()));
        }
        let public_name = self.members.public_name(workspace_id).await?;
        let shown_name = before.as_ref().map_or_else(
            || public_name.clone(),
            |form| form.data().policy_name.clone(),
        );
        let data = LeadFormData {
            name: FORM_NAME.into(),
            intent: LeadIntent::Buy,
            sites: vec![self.site.clone()],
            consent_text: request.consent_text,
            notice: Some(BROKER_SITE_NOTICE.into()),
            policy_url: request.policy_url,
            policy_name: shown_name,
            is_active: request.is_active,
        };
        let form = match before {
            Some(before) => {
                let after = before.updated_of_broker_site(data, public_name)?;
                let event = lead_form_event(actor, AuditAction::Updated, Some(&before), &after)?;
                self.lead_form_repository
                    .update(actor.into(), &before, &after, &event)
                    .await?;
                after
            }
            None => {
                let form = LeadForm::of_broker_site(workspace_id, data)?;
                let event = lead_form_event(actor, AuditAction::Created, None, &form)?;
                self.lead_form_repository
                    .insert_of_broker_site(actor.into(), &form, &event)
                    .await?;
                form
            }
        };

        Ok(SaveBrokerFormResponse { data: form.into() })
    }
}
