#[cfg(test)]
pub mod fakes;
mod followed_deals;
mod photo_preparer;
mod photo_space;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

pub use followed_deals::{FollowedDeal, FollowedDeals};
pub use photo_preparer::{
    LogoPreparer, PhotoLimits, PhotoPreparer, PreparedVersion, UnreadablePhoto, UnusableLogo,
};
pub use photo_space::{Disk, DiskSpace, PhotoSpace, SpaceAlert, SpaceWarning};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn list_active(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError>;

    /// The ids of the ones whose role has the permission.
    async fn list_with(
        &self,
        workspace_id: Uuid,
        permission: &str,
    ) -> Result<Vec<Uuid>, UseCaseError>;
}

/// What the property shows of an owner. Everything else is in the customer's record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerContact {
    pub id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub is_company: bool,
    pub is_removed: bool,
    /// In place of the id, which is never answered, for a customer that the actor does not see.
    pub reference: Option<Uuid>,
}

impl OwnerContact {
    pub fn seen_id(&self) -> Option<Uuid> {
        self.reference.is_none().then_some(self.id)
    }

    /// Where the ones that the actor sees come without it, because their page has it.
    pub fn unseen_whatsapp(&self) -> Option<String> {
        self.reference.map(|_| self.whatsapp.clone())
    }
}

/// Somebody the property names and the actor does not see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnseenPerson {
    pub id: Uuid,
    pub reference: Uuid,
    /// Not who left with a broker: `list_of_property` leaves them out.
    pub is_shown: bool,
}

/// Counted together with what the person reveals, and the files they open, of customers.
#[async_trait]
pub trait RevealLimit: Send + Sync {
    async fn reserve(&self, actor: &Actor) -> Result<(), UseCaseError>;
    async fn reserve_opening(&self, actor: &Actor) -> Result<(), UseCaseError>;
    async fn reserve_preview(&self, actor: &Actor) -> Result<(), UseCaseError>;
}

#[async_trait]
pub trait OwnerDirectory: Send + Sync {
    /// Only the ones the actor sees, by name. An anonymized or merged one is never here.
    async fn list(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<OwnerContact>, UseCaseError>;

    /// The ids of the customers of the account that the actor sees, by a part of the name. Never of a hidden one.
    async fn named(&self, actor: &Actor, text: &str) -> Result<Vec<Uuid>, UseCaseError>;

    /// The owners, signers and parties of a property that the actor sees everything of: in an agency, also
    /// the customers of another broker. As `list` for the rest.
    async fn list_of_property(
        &self,
        actor: &Actor,
        property_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<OwnerContact>, UseCaseError>;

    /// Of these people of the property, the ones that the actor does not see, with the reference that
    /// `list_of_property` gives.
    async fn list_unseen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<UnseenPerson>, UseCaseError>;
}
