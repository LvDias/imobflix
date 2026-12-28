use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{
    FollowedDeal, FollowedDeals, Member, MemberDirectory, OwnerContact, OwnerDirectory,
    RevealLimit, UnseenPerson,
};

#[derive(Default)]
pub struct InMemoryMemberDirectory {
    members: Mutex<Vec<(Uuid, Member)>>,
    permissions: Mutex<Vec<(Uuid, Vec<String>)>>,
}

impl InMemoryMemberDirectory {
    pub fn add(&self, workspace_id: Uuid, member: Member) {
        self.members.lock().unwrap().push((workspace_id, member));
    }

    pub fn allow(&self, member_id: Uuid, permissions: &[&str]) {
        let permissions = permissions.iter().map(|name| name.to_string()).collect();
        self.permissions
            .lock()
            .unwrap()
            .push((member_id, permissions));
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

    async fn list_with(
        &self,
        workspace_id: Uuid,
        permission: &str,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let mut ids = Vec::new();
        for member in self.list_active(workspace_id).await? {
            let permissions = self.permissions.lock().unwrap();
            let is_theirs = |(id, names): &(Uuid, Vec<String>)| {
                *id == member.id && names.iter().any(|name| name == permission)
            };
            if permissions.iter().any(is_theirs) {
                ids.push(member.id);
            }
        }
        Ok(ids)
    }
}

#[derive(Default)]
pub struct InMemoryFollowedDeals {
    deals: Mutex<Vec<FollowedDeal>>,
}

impl InMemoryFollowedDeals {
    pub fn add(&self, deal: FollowedDeal) {
        self.deals.lock().unwrap().push(deal);
    }
}

#[async_trait]
impl FollowedDeals for InMemoryFollowedDeals {
    async fn list(
        &self,
        _actor: &Actor,
        property_ids: &[Uuid],
        page: PageRequest,
    ) -> Result<(Vec<FollowedDeal>, u64), UseCaseError> {
        let mut deals = self.deals.lock().unwrap().clone();
        deals.retain(|deal| property_ids.contains(&deal.property_id));
        let total = deals.len() as u64;
        let from = usize::try_from(page.offset()).unwrap();
        let shown = deals.into_iter().skip(from).take(page.per_page as usize);
        Ok((shown.collect(), total))
    }
}

#[derive(Default)]
pub struct InMemoryOwnerDirectory {
    contacts: Mutex<Vec<(Uuid, OwnerContact)>>,
    /// Each one with who brought them.
    brought: Mutex<Vec<(Uuid, Uuid)>>,
}

impl InMemoryOwnerDirectory {
    pub fn add(&self, workspace_id: Uuid, name: &str) -> Uuid {
        let contact = OwnerContact {
            id: Uuid::now_v7(),
            name: name.into(),
            whatsapp: "+5562900000001".into(),
            is_company: false,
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

    pub fn bring(&self, id: Uuid, member_id: Uuid) {
        self.brought.lock().unwrap().push((id, member_id));
    }

    pub fn brought_by(&self, id: Uuid) -> Option<Uuid> {
        let brought = self.brought.lock().unwrap();
        brought
            .iter()
            .find(|(one, _)| *one == id)
            .map(|(_, member_id)| *member_id)
    }

    pub fn make_company(&self, id: Uuid) {
        for (_, contact) in self.contacts.lock().unwrap().iter_mut() {
            contact.is_company |= contact.id == id;
        }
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

    async fn named(&self, actor: &Actor, text: &str) -> Result<Vec<Uuid>, UseCaseError> {
        let contacts = self.contacts.lock().unwrap();
        let named = contacts.iter().filter(|(workspace_id, contact)| {
            *workspace_id == actor.workspace_id()
                && contact.reference.is_none()
                && contact.name.contains(text)
        });
        Ok(named.map(|(_, contact)| contact.id).collect())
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

    async fn list_unseen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<UnseenPerson>, UseCaseError> {
        let found = self.list_of_property(actor, property_id, ids).await?;
        let unseen = found.into_iter().filter_map(|contact| {
            Some(UnseenPerson {
                id: contact.id,
                reference: contact.reference?,
                is_shown: true,
            })
        });
        Ok(unseen.collect())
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

    async fn reserve_preview(&self, actor: &Actor) -> Result<(), UseCaseError> {
        self.reserve(actor).await
    }
}
