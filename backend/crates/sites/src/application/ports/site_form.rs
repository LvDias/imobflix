use std::fmt;

use async_trait::async_trait;
use shared_kernel::{Actor, ClientIp, UseCaseError};
use uuid::Uuid;

use super::Purpose;

/// What a visitor reads before sending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownForm {
    pub consent_text: String,
    pub consent_version: i32,
    pub notice: Option<String>,
    pub policy_url: Option<String>,
    pub policy_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterestProperty {
    pub property_id: Uuid,
    pub title: String,
    pub purpose: Purpose,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadInterest {
    pub code_number: i32,
    /// `None`: it is not on the site any more. The lead enters all the same.
    pub property: Option<InterestProperty>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SiteLead {
    pub submission_id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub email: Option<String>,
    pub message: Option<String>,
    /// Found by the server from the code, never written by the visitor.
    pub interest: Option<LeadInterest>,
    pub page_url: String,
    pub consent: bool,
    pub consent_version: Option<i32>,
    pub trap: Option<String>,
}

/// Never what the person wrote.
impl fmt::Debug for SiteLead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lead = formatter.debug_struct("SiteLead");
        lead.field("submission_id", &self.submission_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormSettings {
    /// Zero while it was never saved: without a text, and off.
    pub version: i64,
    pub is_active: bool,
    pub consent_text: Option<String>,
    pub consent_version: Option<i32>,
    pub notice: Option<String>,
    pub policy_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFormSettings {
    pub version: i64,
    pub is_active: bool,
    pub consent_text: String,
    pub policy_url: Option<String>,
}

/// The one form of the site of an account.
#[async_trait]
pub trait SiteForm: Send + Sync {
    /// `None` when it does not exist or is off.
    async fn shown(&self, workspace_id: Uuid) -> Result<Option<ShownForm>, UseCaseError>;

    /// The same rules, limits and proof of consent of the form that a broker puts in another site. The same answer
    /// for a new person, a known one, a repetition and a filled trap.
    async fn receive(
        &self,
        workspace_id: Uuid,
        lead: SiteLead,
        client: ClientIp,
    ) -> Result<(), UseCaseError>;

    async fn settings(&self, actor: &Actor) -> Result<FormSettings, UseCaseError>;

    async fn save(
        &self,
        actor: &Actor,
        settings: SaveFormSettings,
    ) -> Result<FormSettings, UseCaseError>;
}
