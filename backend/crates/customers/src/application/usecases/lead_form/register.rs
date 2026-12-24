use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};

use super::site_addresses;
use crate::application::audit::lead_form_event;
use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::{LeadForm, LeadFormData};
use crate::enterprise::value_objects::LeadIntent;

pub struct RegisterLeadFormRequest {
    pub name: String,
    pub intent: LeadIntent,
    pub sites: Vec<String>,
    pub consent_text: String,
    pub policy_url: Option<String>,
}

pub struct RegisterLeadFormResponse {
    pub data: LeadForm,
}

pub struct RegisterLeadFormUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
}

impl RegisterLeadFormUseCase {
    pub fn new(lead_form_repository: Arc<dyn LeadFormRepository>) -> Self {
        Self {
            lead_form_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterLeadFormRequest,
    ) -> Result<RegisterLeadFormResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let data = LeadFormData {
            name: request.name,
            intent: request.intent,
            sites: site_addresses(&request.sites)?,
            consent_text: request.consent_text,
            notice: None,
            policy_url: request.policy_url,
            is_active: true,
        };
        let form = LeadForm::new(actor.workspace_id(), data)?;
        let event = lead_form_event(actor, AuditAction::Created, None, &form)?;
        self.lead_form_repository.insert(&form, &event).await?;

        Ok(RegisterLeadFormResponse { data: form })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLeadFormRepository;
    use crate::enterprise::entities::SITE_FORM_NOTICE;
    use crate::test_support::actor;

    fn request(site: &str) -> RegisterLeadFormRequest {
        RegisterLeadFormRequest {
            name: "Contato".into(),
            intent: LeadIntent::Sell,
            sites: vec![site.into()],
            consent_text: "Autorizo o contato.".into(),
            policy_url: None,
        }
    }

    #[tokio::test]
    async fn an_owner_creates_an_active_form_and_a_broker_does_not() {
        let repository = Arc::new(InMemoryLeadFormRepository::default());
        let use_case = RegisterLeadFormUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let owner = actor(workspace_id, &["workspace:write"]);

        let form = use_case
            .handle(&owner, request("https://exemplo.com/contato"))
            .await
            .unwrap()
            .data;

        assert!(form.data().is_active);
        assert_eq!(form.data().notice.as_deref(), Some(SITE_FORM_NOTICE));
        assert_eq!(form.data().sites[0].origin(), "https://exemplo.com");
        let stored = repository.find_by_key(form.key()).await.unwrap();
        assert_eq!(stored, Some(form.clone()));
        assert_eq!(
            repository.events()[0].payload["changes"],
            json!({
                "name": "Contato",
                "intent": "sell",
                "sites": ["https://exemplo.com"],
                "is_active": true,
                "consent_version": 1,
                "key": { "changed": true },
            })
        );

        let invalid = use_case.handle(&owner, request("http://exemplo.com")).await;
        assert_eq!(invalid.err().unwrap().status().as_u16(), 422);
        let broker = actor(workspace_id, &["customer:write"]);
        let refused = use_case.handle(&broker, request("https://a.com")).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        assert_eq!(repository.events().len(), 1);
    }
}
