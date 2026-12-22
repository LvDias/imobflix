use shared_kernel::{AuditAction, AuditChanges, AuditEntry, Channel, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::MembershipRepository;

pub mod confirm;
pub mod disable;
pub mod get;
pub mod start;
pub mod verify_second_step;

#[cfg(test)]
mod fixture;

async fn two_factor_event(
    memberships: &dyn MembershipRepository,
    action: AuditAction,
    user_id: Uuid,
    two_factor_id: Uuid,
    changes: AuditChanges,
) -> Result<Option<OutboxEvent>, UseCaseError> {
    memberships
        .find_by_user_id(user_id)
        .await?
        .map(|member| {
            let actor = member.actor(Channel::Web);
            AuditEntry::new(&actor, action, "two_factor", two_factor_id, changes)
                .into_event(member.workspace_id())
        })
        .transpose()
}
