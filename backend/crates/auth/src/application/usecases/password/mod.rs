pub mod change;
pub mod request_recovery;
pub mod reset;
pub mod send_recovery_link;

use shared_kernel::{AuditAction, AuditChanges, AuditEntry, Channel, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::ports::HashPurpose;
use crate::application::repositories::traits::MembershipRepository;

const RECOVERY_TOKEN: HashPurpose<'static> = HashPurpose::Token("password_recovery");

async fn password_event(
    memberships: &dyn MembershipRepository,
    user_id: Uuid,
    reason: &str,
) -> Result<Option<OutboxEvent>, UseCaseError> {
    memberships
        .find_by_user_id(user_id)
        .await?
        .map(|member| {
            AuditEntry::new(
                &member.actor(Channel::Web),
                AuditAction::Updated,
                "user",
                user_id,
                AuditChanges::new()
                    .changed("password")
                    .value("reason", reason),
            )
            .into_event(member.workspace_id())
        })
        .transpose()
}
