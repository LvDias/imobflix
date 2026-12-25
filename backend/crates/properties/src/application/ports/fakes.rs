use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{Member, MemberDirectory, OwnerContact, OwnerDirectory, RevealLimit};

#[derive(Default)]
pub struct InMemoryMemberDirectory {
    members: Mutex<Vec<(Uuid, Member)>>,
}

impl InMemoryMemberDirectory {
    pub fn add(&self, workspace_id: Uuid, member: Member) {
        self.members.lock().unwrap().push((workspace_id, member));
    }

    pub fn remove(&self, member_id: Uuid) {
        let mut members = self.members.lock().unwrap();
        members.retain(|(_, member)| member.id != member_id);
    }
}

#[async_trait]
impl MemberDirectory for InMemoryMemberDirectory {
    async fn list_active(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        let members = self.members.lock().unwrap();
        let of_workspace = members.iter().filter(|(id, _)| *id == workspace_id);
        Ok(of_workspace.map(|(_, member)| member.clone()).collect())
    }
}

#[derive(Default)]
pub struct InMemoryOwnerDirectory {
    contacts: Mutex<Vec<(Uuid, OwnerContact)>>,
}

impl InMemoryOwnerDirectory {
    pub fn add(&self, workspace_id: Uuid, name: &str) -> Uuid {
        let contact = OwnerContact {
            id: Uuid::now_v7(),
            name: name.into(),
            whatsapp: "+5562900000001".into(),
            is_removed: false,
            reference: None,
        };
        let id = contact.id;
        self.contacts.lock().unwrap().push((workspace_id, contact));
        id
    }

    /// As a customer of another broker.
    pub fn hide(&self, id: Uuid) -> Uuid {
        let reference = Uuid::now_v7();
        for (_, contact) in self.contacts.lock().unwrap().iter_mut() {
            if contact.id == id {
                contact.reference = Some(reference);
            }
        }
        reference
    }

    pub fn remove(&self, id: Uuid) {
        for (_, contact) in self.contacts.lock().unwrap().iter_mut() {
            contact.is_removed |= contact.id == id;
        }
    }
}

#[async_trait]
impl OwnerDirectory for InMemoryOwnerDirectory {
    async fn list(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<OwnerContact>, UseCaseError> {
        let mut found = self.list_of_property(actor, Uuid::nil(), ids).await?;
        found.retain(|contact| contact.reference.is_none());
        Ok(found)
    }

    async fn list_of_property(
        &self,
        actor: &Actor,
        _: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<OwnerContact>, UseCaseError> {
        let contacts = self.contacts.lock().unwrap();
        let mut found: Vec<_> = contacts
            .iter()
            .filter(|(workspace_id, contact)| {
                *workspace_id == actor.workspace_id() && ids.contains(&contact.id)
            })
            .map(|(_, contact)| contact.clone())
            .collect();
        found.sort_by(|one, other| one.name.cmp(&other.name));
        Ok(found)
    }
}

#[derive(Default)]
pub struct InMemoryRevealLimit {
    pub is_reached: bool,
}

#[async_trait]
impl RevealLimit for InMemoryRevealLimit {
    async fn reserve(&self, _: &Actor) -> Result<(), UseCaseError> {
        match self.is_reached {
            true => Err(UseCaseError::Forbidden),
            false => Ok(()),
        }
    }

    async fn reserve_opening(&self, actor: &Actor) -> Result<(), UseCaseError> {
        self.reserve(actor).await
    }
}
