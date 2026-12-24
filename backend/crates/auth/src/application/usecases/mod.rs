pub mod agency_rule;
pub mod cleanup;
pub mod contact_change;
pub mod invitation;
pub mod marketing_consent;
pub mod member;
pub mod notice;
pub mod own_data;
pub mod password;
pub mod person_event;
pub mod profile;
pub mod session;
pub mod sign_up;
pub mod terms;
pub mod two_factor;
pub mod workspace;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::{Membership, MembershipRepository};

async fn require_manager(
    actor: &Actor,
    membership_repository: &dyn MembershipRepository,
) -> Result<Membership, UseCaseError> {
    actor.require("member:write")?;
    membership_repository
        .find(actor.workspace_id(), actor.user_id())
        .await?
        .ok_or(UseCaseError::Forbidden)
}
