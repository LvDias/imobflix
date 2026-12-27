use std::sync::Arc;

use shared_kernel::{ClientIp, UseCaseError};
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::LeadFormRepository;
use crate::application::usecases::lead_form::open::OpenForm;
use crate::application::usecases::lead_form::receive::{
    ReceiveSiteLeadRequest, ReceiveSiteLeadUseCase, SiteInterest, SiteLeadFields,
};
use crate::enterprise::value_objects::SiteAddress;

pub struct ReceiveBrokerLeadRequest {
    /// From the address of the site, never from the visitor.
    pub workspace_id: Uuid,
    pub client: ClientIp,
    pub submission_id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub email: Option<String>,
    pub message: Option<String>,
    pub interest: Option<SiteInterest>,
    pub page_url: String,
    pub consent: bool,
    pub consent_version: Option<i32>,
    pub trap: Option<String>,
}

/// Without an `Actor`: the gate of the site is of who calls.
pub struct ReceiveBrokerLeadUseCase {
    lead_form_repository: Arc<dyn LeadFormRepository>,
    members: Arc<dyn MemberDirectory>,
    receive: ReceiveSiteLeadUseCase,
    site: SiteAddress,
}

impl ReceiveBrokerLeadUseCase {
    pub fn new(
        lead_form_repository: Arc<dyn LeadFormRepository>,
        members: Arc<dyn MemberDirectory>,
        receive: ReceiveSiteLeadUseCase,
        site: SiteAddress,
    ) -> Self {
        Self {
            lead_form_repository,
            members,
            receive,
            site,
        }
    }

    pub async fn handle(&self, request: ReceiveBrokerLeadRequest) -> Result<(), UseCaseError> {
        let form = self
            .lead_form_repository
            .find_of_broker_site(request.workspace_id)
            .await?
            .filter(|form| form.data().is_active)
            .ok_or(UseCaseError::NotFound("lead_form"))?;
        if self.members.is_suspended(request.workspace_id).await? {
            return Err(UseCaseError::NotFound("lead_form"));
        }
        self.receive
            .handle(ReceiveSiteLeadRequest {
                open: OpenForm {
                    form,
                    site: self.site.clone(),
                    is_broker_site: true,
                },
                client: request.client.limit_subject(),
                fields: SiteLeadFields {
                    submission_id: request.submission_id,
                    name: request.name,
                    whatsapp: request.whatsapp,
                    email: request.email,
                    message: request.message,
                    interest: request.interest,
                    page_url: request.page_url,
                    consent: request.consent,
                    consent_version: request.consent_version,
                    trap: request.trap,
                    ..SiteLeadFields::default()
                },
            })
            .await
    }
}
