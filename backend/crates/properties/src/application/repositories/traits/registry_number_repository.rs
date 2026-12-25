use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use uuid::Uuid;

use super::AddressMatch;
use crate::application::scope::SeenBy;
use crate::enterprise::entities::Property;
use crate::enterprise::value_objects::RegistryNumber;

pub struct RegistryNumberUpdate {
    pub before: Property,
    pub after: Property,
    pub registry_number: Option<RegistryNumber>,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[async_trait]
pub trait RegistryNumberRepository: Send + Sync {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<RegistryNumber>, UseCaseError>;

    async fn save(&self, actor: &Actor, update: RegistryNumberUpdate) -> Result<(), UseCaseError>;

    async fn list_matches(
        &self,
        seen: SeenBy,
        registry_number: &RegistryNumber,
        except_id: Option<Uuid>,
    ) -> Result<Vec<AddressMatch>, UseCaseError>;

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
