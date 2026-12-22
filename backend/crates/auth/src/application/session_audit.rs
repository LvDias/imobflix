use shared_kernel::{AuditAction, AuditChanges, AuditEntry, Channel, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::MembershipRepository;

pub async fn session_event(
    memberships: &dyn MembershipRepository,
    channel: Channel,
    action: AuditAction,
    user_id: Uuid,
    session_id: Uuid,
    changes: AuditChanges,
) -> Result<Option<OutboxEvent>, UseCaseError> {
    memberships
        .find_by_user_id(user_id)
        .await?
        .map(|member| {
            let actor = member.actor(channel);
            AuditEntry::new(&actor, action, "session", session_id, changes)
                .into_event(member.workspace_id())
        })
        .transpose()
}
