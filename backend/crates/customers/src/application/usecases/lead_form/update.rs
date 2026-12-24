use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::site_addresses;
use crate::application::audit::lead_form_event;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::{LeadForm, LeadFormData, SITE_FORM_NOTICE};
use crate::enterprise::value_objects::LeadIntent;

#[derive(Default)]
pub struct LeadFormChanges {
    pub name: Option<String>,
    pub intent: Option<LeadIntent>,
    pub sites: Option<Vec<String>>,
    pub consent_text: Option<String>,
    pub policy_url: Option<Option<String>>,
    pub update_notice: bool,
    pub is_active: Option<bool>,
}

pub struct UpdateLeadFormRequest {
    pub id: Uuid,
    pub version: i64,
    pub changes: LeadFormChanges,
}

pub struct UpdateLeadFormResponse {
    pub data: LeadForm,
}

pub struct UpdateLeadFormUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl UpdateLeadFormUseCase {
    pub fn new(
        lead_form_repository: Arc<dyn LeadFormRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            lead_form_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateLeadFormRequest,
    ) -> Result<UpdateLeadFormResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let before = self
            .lead_form_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("lead_form"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("lead_form".into()));
        }
        let old = before.data().clone();
        let changes = request.changes;
        let public_name = self.members.public_name(actor.workspace_id()).await?;
        let data = LeadFormData {
            name: changes.name.unwrap_or(old.name),
            intent: changes.intent.unwrap_or(old.intent),
            sites: match changes.sites {
                Some(sites) => site_addresses(&sites)?,
                None => old.sites,
            },
            consent_text: changes.consent_text.unwrap_or(old.consent_text),
            notice: match changes.update_notice {
                true => Some(SITE_FORM_NOTICE.into()),
                false => old.notice,
            },
            policy_url: changes.policy_url.unwrap_or(old.policy_url),
            policy_name: match changes.update_notice {
                true => public_name.clone(),
                false => old.policy_name,
            },
            is_active: changes.is_active.unwrap_or(old.is_active),
        };
        let after = before.updated(data, public_name)?;
        if before.data() == after.data() {
            return Ok(UpdateLeadFormResponse { data: before });
        }
        let event = lead_form_event(actor, AuditAction::Updated, Some(&before), &after)?;
        self.lead_form_repository
            .update(actor.into(), &before, &after, &event)
            .await?;

        Ok(UpdateLeadFormResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryLeadFormRepository;
    use crate::test_support::{actor, lead_form_data};

    #[tokio::test]
    async fn a_form_without_the_notice_gains_it_with_any_new_number_or_when_asked() {
        let workspace_id = Uuid::now_v7();
        let old = LeadFormData {
            notice: None,
            ..lead_form_data()
        };
        let id = Uuid::now_v7();
        let form = LeadForm::restore(id, workspace_id, 1, Uuid::now_v7(), 1, old);
        let owner = actor(workspace_id, &["workspace:write"]);
        let update = async |form: &LeadForm, name, changes| {
            let repository = InMemoryLeadFormRepository::default().with(form.clone());
            let use_case = UpdateLeadFormUseCase::new(
                Arc::new(repository),
                Arc::new(InMemoryMemberDirectory::known_as(name)),
            );
            let request = UpdateLeadFormRequest {
                id,
                version: form.version(),
                changes,
            };
            use_case.handle(&owner, request).await.unwrap().data
        };
        let link = "https://exemplo.com.br/privacidade";
        let policy = |url: Option<&str>| LeadFormChanges {
            policy_url: Some(url.map(String::from)),
            ..LeadFormChanges::default()
        };
        let notice = || LeadFormChanges {
            update_notice: true,
            ..LeadFormChanges::default()
        };

        let shown = |form: &LeadForm| {
            let data = form.data().clone();
            let policy = data.policy_url.map(|url| (url, data.policy_name));
            (form.consent_version(), data.notice, policy)
        };
        let current = Some(SITE_FORM_NOTICE.to_string());

        let off = || LeadFormChanges {
            is_active: Some(false),
            ..LeadFormChanges::default()
        };
        let ana = Some("Ana Imóveis");
        let with = |name: &str| Some((link.to_string(), Some(name.to_string())));

        assert_eq!(shown(&update(&form, ana, off()).await), (1, None, None));
        let noticed = update(&form, ana, notice()).await;
        assert_eq!(shown(&noticed), (2, current.clone(), None));
        assert_eq!(update(&noticed, ana, notice()).await, noticed);
        let unnamed = update(&form, None, policy(Some(link))).await;
        let without_name = Some((link.to_string(), None));
        assert_eq!(shown(&unnamed), (2, current.clone(), without_name));
        let linked = update(&form, ana, policy(Some(link))).await;
        assert_eq!(shown(&linked), (2, current.clone(), with("Ana Imóveis")));
        assert_eq!(update(&linked, ana, notice()).await, linked);

        let bia = Some("Bia Imóveis");
        let paused = update(&linked, bia, off()).await;
        assert_eq!(shown(&paused), shown(&linked));
        let renamed = update(&linked, bia, notice()).await;
        assert_eq!(shown(&renamed), (3, current.clone(), with("Bia Imóveis")));
        let unlinked = update(&linked, ana, policy(None)).await;
        assert_eq!(shown(&unlinked), (3, current, None));
    }

    #[tokio::test]
    async fn an_update_keeps_what_was_omitted_and_refuses_stale_foreign_and_forbidden() {
        let workspace_id = Uuid::now_v7();
        let form = LeadForm::new(workspace_id, lead_form_data()).unwrap();
        let repository = Arc::new(InMemoryLeadFormRepository::default().with(form.clone()));
        let use_case = UpdateLeadFormUseCase::new(
            repository.clone(),
            Arc::new(InMemoryMemberDirectory::default()),
        );
        let update = async |workspace_id, permission, version, changes| {
            let request = UpdateLeadFormRequest {
                id: form.id(),
                version,
                changes,
            };
            use_case
                .handle(&actor(workspace_id, &[permission]), request)
                .await
                .map(|response| response.data)
        };
        let off = || LeadFormChanges {
            is_active: Some(false),
            consent_text: Some("Outro texto".into()),
            ..LeadFormChanges::default()
        };
        let write = "workspace:write";

        let same = update(workspace_id, write, 1, LeadFormChanges::default()).await;
        assert_eq!(same.unwrap(), form);
        assert!(repository.events().is_empty());

        let after = update(workspace_id, write, 1, off()).await.unwrap();
        assert_eq!((after.version(), after.consent_version()), (2, 2));
        assert_eq!(after.data().name, form.data().name);
        assert_eq!(after.key(), form.key());
        assert_eq!(
            repository.events()[0].payload["changes"],
            json!({ "is_active": false, "consent_version": 2 })
        );

        let stale = update(workspace_id, write, 1, off()).await.unwrap_err();
        assert_eq!(stale.status().as_u16(), 409);
        let foreign = update(Uuid::now_v7(), write, 2, off()).await.unwrap_err();
        assert_eq!(foreign.status().as_u16(), 404);
        let broker = update(workspace_id, "customer:write", 2, off()).await;
        assert_eq!(broker.unwrap_err().status().as_u16(), 403);
    }
}
