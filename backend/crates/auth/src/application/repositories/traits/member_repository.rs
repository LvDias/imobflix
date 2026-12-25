use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::Member;
use crate::enterprise::value_objects::Email;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberProfile {
    pub member: Member,
    pub name: String,
    pub email: Email,
    /// The person closed their own account, and is still a member of this one.
    pub is_person_removed: bool,
}

#[async_trait]
pub trait MemberRepository: Send + Sync {
    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberProfile>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<MemberProfile>, u64), UseCaseError>;

    async fn has_email(&self, workspace_id: Uuid, email: &Email) -> Result<bool, UseCaseError>;

    async fn update(
        &self,
        before: &Member,
        after: &Member,
        actor: &Actor,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;

    async fn remove(
        &self,
        member: &Member,
        actor: &Actor,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;
}
