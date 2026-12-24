pub mod get;
pub mod list_matches;
pub mod reveal;
pub mod set;

use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::RegistryNumberRepository;
use crate::application::usecases::property::{PropertyDesk, READ};

const READ_DOCUMENTS: &str = "customer:document";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskedRegistryNumber {
    pub property_version: i64,
    pub masked: Option<String>,
}

#[derive(Clone)]
pub struct RegistryNumberDesk {
    pub property_desk: PropertyDesk,
    pub registry_number_repository: Arc<dyn RegistryNumberRepository>,
}

impl RegistryNumberDesk {
    async fn masked(&self, actor: &Actor, id: Uuid) -> Result<MaskedRegistryNumber, UseCaseError> {
        let property = self.property_desk.find(actor, id).await?.property;
        let number = self
            .registry_number_repository
            .find(actor.workspace_id(), id);
        Ok(MaskedRegistryNumber {
            property_version: property.record().version,
            masked: number.await?.map(|number| number.masked()),
        })
    }
}

fn require_document(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require(READ)?;
    actor.require(READ_DOCUMENTS)?;
    match actor.channel() {
        Channel::Web => Ok(()),
        _ => Err(UseCaseError::Forbidden),
    }
}
