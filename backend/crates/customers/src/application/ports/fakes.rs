use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{Member, MemberDirectory};

#[derive(Default)]
pub struct InMemoryMemberDirectory {
    members: Vec<(Uuid, Member)>,
}

impl InMemoryMemberDirectory {
    pub fn with(mut self, workspace_id: Uuid, member: Member) -> Self {
        self.members.push((workspace_id, member));
        self
    }
}

#[async_trait]
impl MemberDirectory for InMemoryMemberDirectory {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        Ok(self
            .members
            .iter()
            .filter(|(workspace, _)| *workspace == workspace_id)
            .map(|(_, member)| member.clone())
            .collect())
    }
}

#[tokio::test]
async fn members_of_another_workspace_are_absent() {
    let workspace_id = Uuid::now_v7();
    let ana = Member {
        id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
        name: "Ana Inventada".into(),
        is_owner: true,
        is_active: true,
    };
    let directory = InMemoryMemberDirectory::default().with(workspace_id, ana.clone());

    assert_eq!(directory.list(workspace_id).await.unwrap(), [ana]);
    assert_eq!(directory.list(Uuid::now_v7()).await.unwrap(), []);
}
