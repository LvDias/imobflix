use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::Owner;

#[async_trait]
pub trait DashboardMembers: Send + Sync {
    async fn find(&self, workspace_id: Uuid, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError>;

    /// Which of these memberships ended before this moment.
    async fn ended_before(
        &self,
        member_ids: &[Uuid],
        at: OffsetDateTime,
    ) -> Result<Vec<Uuid>, UseCaseError>;
}

/// Always from the session, never from what the request says.
pub async fn owner_of(
    members: &dyn DashboardMembers,
    actor: &Actor,
) -> Result<Owner, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let member_id = members
        .find(workspace_id, actor.user_id())
        .await?
        .ok_or(UseCaseError::Forbidden)?;
    Ok(Owner {
        workspace_id,
        member_id,
    })
}

#[cfg(test)]
#[derive(Clone)]
pub struct FixedMember {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub ended_at: Option<OffsetDateTime>,
}

#[cfg(test)]
pub struct FixedMembers(pub Vec<FixedMember>);

#[cfg(test)]
#[async_trait]
impl DashboardMembers for FixedMembers {
    async fn find(&self, workspace_id: Uuid, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        let member = self.0.iter().find(|member| {
            (member.workspace_id, member.user_id) == (workspace_id, user_id)
                && member.ended_at.is_none()
        });
        Ok(member.map(|member| member.id))
    }

    async fn ended_before(
        &self,
        member_ids: &[Uuid],
        at: OffsetDateTime,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let ended = self.0.iter().filter(|member| {
            member_ids.contains(&member.id) && member.ended_at.is_some_and(|ended| ended < at)
        });
        Ok(ended.map(|member| member.id).collect())
    }
}
