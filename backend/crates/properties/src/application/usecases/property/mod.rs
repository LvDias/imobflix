pub mod changes;
pub mod get;
pub mod list;
pub mod list_history;
pub mod list_matches;
pub mod list_places;
pub mod list_price_changes;
pub mod list_removed;
pub mod register;
pub mod remove;
pub mod restore;
pub mod set_status;
pub mod update;

#[cfg(test)]
pub mod scene;

use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{PropertyRepository, StoredProperty};
use crate::enterprise::entities::Property;

pub const READ: &str = "property:read";
pub const WRITE: &str = "property:write";
pub const MANAGE: &str = "property:manage";
pub const READ_DOCUMENTS: &str = "customer:document";

/// What is as sensitive as the documents of a customer: registry number, files and authorization.
pub fn require_documents(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require(READ)?;
    actor.require(READ_DOCUMENTS)?;
    match actor.channel() {
        Channel::Web => Ok(()),
        _ => Err(UseCaseError::Forbidden),
    }
}

#[derive(Debug, Clone)]
pub struct PropertyDetails {
    pub stored: StoredProperty,
    pub can_manage: bool,
    pub shows_private_notes: bool,
}

#[derive(Clone)]
pub struct PropertyDesk {
    pub property_repository: Arc<dyn PropertyRepository>,
    member_directory: Arc<dyn MemberDirectory>,
}

impl PropertyDesk {
    pub fn new(
        property_repository: Arc<dyn PropertyRepository>,
        member_directory: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            property_repository,
            member_directory,
        }
    }

    pub async fn find(&self, actor: &Actor, id: Uuid) -> Result<StoredProperty, UseCaseError> {
        self.property_repository
            .find(actor.workspace_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("property"))
    }

    async fn details(&self, actor: &Actor, id: Uuid) -> Result<PropertyDetails, UseCaseError> {
        let stored = self.find(actor, id).await?;
        let member_id = self.member_id(actor).await?;
        Ok(PropertyDetails {
            can_manage: can_manage(actor, member_id, &stored.property),
            shows_private_notes: actor.require(WRITE).is_ok(),
            stored,
        })
    }

    pub async fn member_id(&self, actor: &Actor) -> Result<Uuid, UseCaseError> {
        let members = self.member_directory.list_active(actor.workspace_id());
        members
            .await?
            .into_iter()
            .find(|member| member.user_id == actor.user_id())
            .map(|member| member.id)
            .ok_or(UseCaseError::Forbidden)
    }

    pub async fn names(&self, workspace_id: Uuid) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let members = self.member_directory.list_active(workspace_id).await?;
        let names = members.into_iter().map(|member| (member.id, member.name));
        Ok(names.collect())
    }
}

fn can_manage(actor: &Actor, member_id: Uuid, property: &Property) -> bool {
    actor.require(WRITE).is_ok()
        && (actor.require(MANAGE).is_ok() || property.record().registered_by_member_id == member_id)
}
