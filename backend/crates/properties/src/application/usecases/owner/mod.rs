pub mod list;
pub mod list_properties;
pub mod set;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::{OwnerContact, OwnerDirectory};
use crate::application::repositories::traits::OwnerRepository;
use crate::application::usecases::property::PropertyDesk;

pub const READ_CUSTOMERS: &str = "customer:read";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyOwners {
    pub property_version: i64,
    pub owners: Vec<OwnerContact>,
}

#[derive(Clone)]
pub struct OwnerDesk {
    pub property_desk: PropertyDesk,
    pub owner_repository: Arc<dyn OwnerRepository>,
    pub owner_directory: Arc<dyn OwnerDirectory>,
}

impl OwnerDesk {
    async fn owners(&self, actor: &Actor, id: Uuid) -> Result<PropertyOwners, UseCaseError> {
        let property = self.property_desk.find(actor, id).await?.property;
        let ids = self
            .owner_repository
            .list_ids(actor.workspace_id(), id)
            .await?;
        Ok(PropertyOwners {
            property_version: property.record().version,
            owners: self
                .owner_directory
                .list_of_property(actor, id, &ids)
                .await?,
        })
    }
}
