pub mod changes;
pub mod get;
pub mod get_overview;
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
use crate::application::scope::{Access, Scope};
use crate::enterprise::entities::Property;
use crate::enterprise::value_objects::BelongsTo;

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
    pub listing: Option<ListingDetails>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingDetails {
    pub belongs_to: BelongsTo,
    pub captor: Option<String>,
    pub is_captor: bool,
    pub can_edit: bool,
    pub can_change_captor: bool,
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

    /// Only for who sees everything of it: whoever sees the overview reads it by `seen`.
    pub async fn find(&self, actor: &Actor, id: Uuid) -> Result<StoredProperty, UseCaseError> {
        match self.seen(actor, id).await? {
            (stored, Access::Everything) => Ok(stored),
            (_, Access::Overview) => Err(UseCaseError::NotFound("property")),
        }
    }

    /// Also of a removed one, which the caller answers for: only who sees everything of it goes on.
    pub async fn allow(&self, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        let (repository, workspace_id) = (&self.property_repository, actor.workspace_id());
        let property = match repository.find(workspace_id, id).await? {
            Some(stored) => Some(stored.property),
            None => repository.find_removed(workspace_id, id).await?,
        };
        let access = property.and_then(|property| Scope::from(actor).access(property.record()));
        match access {
            Some(Access::Everything) => Ok(()),
            _ => Err(UseCaseError::NotFound("property")),
        }
    }

    async fn seen(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<(StoredProperty, Access), UseCaseError> {
        self.property_repository
            .find(actor.workspace_id(), id)
            .await?
            .and_then(|stored| {
                let access = Scope::from(actor).access(stored.property.record())?;
                Some((stored, access))
            })
            .ok_or(UseCaseError::NotFound("property"))
    }

    async fn listing(
        &self,
        actor: &Actor,
        stored: &StoredProperty,
    ) -> Result<Option<ListingDetails>, UseCaseError> {
        let record = stored.property.record();
        let Some(listing) = &record.listing else {
            return Ok(None);
        };
        let scope = Scope::from(actor);
        let mut names = self.names(actor.workspace_id()).await?;
        Ok(Some(ListingDetails {
            belongs_to: listing.belongs_to,
            captor: listing.captor_member_id.and_then(|id| names.remove(&id)),
            is_captor: scope.is_captor(listing),
            can_edit: scope.can_edit(record),
            can_change_captor: scope.can_change_captor(listing),
        }))
    }

    async fn details(&self, actor: &Actor, id: Uuid) -> Result<PropertyDetails, UseCaseError> {
        let stored = self.find(actor, id).await?;
        let member_id = self.member_id(actor).await?;
        Ok(PropertyDetails {
            can_manage: can_manage(actor, member_id, &stored.property),
            shows_private_notes: actor.require(WRITE).is_ok(),
            listing: self.listing(actor, &stored).await?,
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
    Scope::from(actor).can_remove(member_id, property.record())
}
