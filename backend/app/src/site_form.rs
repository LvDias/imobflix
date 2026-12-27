use async_trait::async_trait;
use customers::{
    BrokerForm, BrokerFormSettings, ReceiveBrokerLeadRequest, SaveBrokerFormRequest,
    ShowBrokerFormRequest, ShownProperty, SiteInterest,
};
use shared_kernel::{Actor, ClientIp, UseCaseError};
use sites::{FormSettings, LeadInterest, Purpose, SaveFormSettings, ShownForm, SiteForm, SiteLead};
use uuid::Uuid;

/// The form of the site, kept by `customers`.
pub struct FormOfSites(pub BrokerForm);

fn settings(form: BrokerFormSettings) -> FormSettings {
    FormSettings {
        version: form.version,
        is_active: form.is_active,
        consent_text: form.consent_text,
        consent_version: form.consent_version,
        notice: form.notice,
        policy_url: form.policy_url,
    }
}

fn interest(found: LeadInterest) -> SiteInterest {
    SiteInterest {
        code_number: found.code_number,
        property: found.property.map(|property| ShownProperty {
            id: property.property_id,
            title: property.title,
            is_to_rent: property.purpose == Purpose::Rent,
        }),
    }
}

#[async_trait]
impl SiteForm for FormOfSites {
    async fn shown(&self, workspace_id: Uuid) -> Result<Option<ShownForm>, UseCaseError> {
        let request = ShowBrokerFormRequest { workspace_id };
        let shown = self.0.show.handle(request).await?.data;
        Ok(shown.map(|form| ShownForm {
            consent_text: form.consent_text,
            consent_version: form.consent_version,
            notice: form.notice,
            policy_url: form.policy_url,
            policy_name: form.policy_name,
        }))
    }

    async fn receive(
        &self,
        workspace_id: Uuid,
        lead: SiteLead,
        client: ClientIp,
    ) -> Result<(), UseCaseError> {
        let request = ReceiveBrokerLeadRequest {
            workspace_id,
            client,
            submission_id: lead.submission_id,
            name: lead.name,
            whatsapp: lead.whatsapp,
            email: lead.email,
            message: lead.message,
            interest: lead.interest.map(interest),
            page_url: lead.page_url,
            consent: lead.consent,
            consent_version: lead.consent_version,
            trap: lead.trap,
        };
        self.0.receive.handle(request).await
    }

    async fn settings(&self, actor: &Actor) -> Result<FormSettings, UseCaseError> {
        Ok(settings(self.0.get.handle(actor).await?.data))
    }

    async fn save(
        &self,
        actor: &Actor,
        wanted: SaveFormSettings,
    ) -> Result<FormSettings, UseCaseError> {
        let request = SaveBrokerFormRequest {
            version: wanted.version,
            is_active: wanted.is_active,
            consent_text: wanted.consent_text,
            policy_url: wanted.policy_url,
        };
        Ok(settings(self.0.save.handle(actor, request).await?.data))
    }
}
