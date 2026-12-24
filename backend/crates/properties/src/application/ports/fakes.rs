use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{Member, MemberDirectory};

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
