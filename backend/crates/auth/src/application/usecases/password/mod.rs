pub mod change;
pub mod request_recovery;
pub mod reset;
pub mod send_change_notice;
pub mod send_recovery_link;

use shared_kernel::{AuditChanges, AuditEntry, Channel, OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::HashPurpose;
use crate::application::repositories::traits::MembershipRepository;
use crate::enterprise::value_objects::Email;

const RECOVERY_TOKEN: HashPurpose<'static> = HashPurpose::Token("password_recovery");

pub struct ChangedPassword {
    pub email: Email,
    pub at: OffsetDateTime,
}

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
                "updated",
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
