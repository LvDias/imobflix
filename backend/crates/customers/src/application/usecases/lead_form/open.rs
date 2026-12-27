use std::sync::Arc;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::LeadFormRepository;
use crate::enterprise::entities::LeadForm;
use crate::enterprise::value_objects::SiteAddress;

pub struct OpenLeadFormRequest {
    pub key: Uuid,
    pub origin: Option<String>,
}

pub struct OpenForm {
    pub form: LeadForm,
    pub site: SiteAddress,
    /// The form of the site that we host, whose requests are told by e-mail.
    pub is_broker_site: bool,
}

pub struct OpenLeadFormResponse {
    pub data: OpenForm,
}

pub struct OpenLeadFormUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl OpenLeadFormUseCase {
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
        request: OpenLeadFormRequest,
    ) -> Result<OpenLeadFormResponse, UseCaseError> {
        let form = self
            .lead_form_repository
            .find_by_key(request.key)
            .await?
            .filter(|form| form.data().is_active)
            .ok_or(UseCaseError::NotFound("lead_form"))?;
        if self.members.is_suspended(form.workspace_id()).await? {
            return Err(UseCaseError::NotFound("lead_form"));
        }
        let site = request
            .origin
            .and_then(|origin| form.site(&origin).cloned())
            .ok_or(UseCaseError::Forbidden)?;

        Ok(OpenLeadFormResponse {
            data: OpenForm {
                form,
                site,
                is_broker_site: false,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryLeadFormRepository;
    use crate::enterprise::entities::LeadFormData;
    use crate::test_support::lead_form_data;

    #[tokio::test]
    async fn only_an_active_form_opens_and_only_for_its_sites() {
        let form = LeadForm::new(Uuid::now_v7(), lead_form_data()).unwrap();
        let off = LeadFormData {
            is_active: false,
            ..lead_form_data()
        };
        let off = LeadForm::new(Uuid::now_v7(), off).unwrap();
        let suspended = LeadForm::new(Uuid::now_v7(), lead_form_data()).unwrap();
        let repository = InMemoryLeadFormRepository::default()
            .with(form.clone())
            .with(off.clone())
            .with(suspended.clone());
        let members = InMemoryMemberDirectory::suspended(suspended.workspace_id());
        let use_case = OpenLeadFormUseCase::new(Arc::new(repository), Arc::new(members));
        let open = async |key, origin: Option<&str>| {
            let request = OpenLeadFormRequest {
                key,
                origin: origin.map(String::from),
            };
            match use_case.handle(request).await {
                Ok(_) => 200,
                Err(error) => error.status().as_u16(),
            }
        };
        let site = Some("https://www.exemplo.com.br");

        assert_eq!(open(form.key(), site).await, 200);
        assert_eq!(open(off.key(), site).await, 404);
        assert_eq!(open(suspended.key(), site).await, 404);
        assert_eq!(open(form.id(), site).await, 404);
        for origin in [
            None,
            Some("null"),
            Some("https://exemplo.com.br"),
            Some("http://www.exemplo.com.br"),
            Some("https://www.exemplo.com.br.outro.com"),
        ] {
            assert_eq!(open(form.key(), origin).await, 403, "{origin:?}");
        }
    }
}
