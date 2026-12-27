use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::MissingItem;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerCreci {
    pub number: String,
    pub state: String,
    pub is_company: bool,
}

/// Only the public part of the profile, and what is missing in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broker {
    pub user_id: Uuid,
    pub professional_name: Option<String>,
    pub creci: Option<BrokerCreci>,
    pub presentation: Option<String>,
    pub cities: Vec<String>,
    pub neighborhoods: Vec<String>,
    pub specialties: Vec<String>,
    pub languages: Vec<String>,
    /// Changes when another photo is sent. It never leaves the server.
    pub photo_key: Option<String>,
    /// Empty when the site may be on.
    pub missing: Vec<MissingItem>,
}

#[async_trait]
pub trait BrokerDirectory: Send + Sync {
    /// The owner of an individual account. `None` when it is an agency, suspended, closed, or does not exist.
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Broker>, UseCaseError>;

    /// The photo of the profile as it was sent, with its metadata: only for `PortraitPreparer`.
    async fn photo(&self, workspace_id: Uuid) -> Result<Option<Vec<u8>>, UseCaseError>;
}
