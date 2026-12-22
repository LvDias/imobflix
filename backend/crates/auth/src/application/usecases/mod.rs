pub mod cleanup;
pub mod contact_change;
pub mod invitation;
pub mod marketing_consent;
pub mod member;
pub mod notice;
pub mod password;
pub mod profile;
pub mod session;
pub mod sign_up;
pub mod two_factor;
pub mod workspace;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::MembershipRepository;
use crate::enterprise::entities::Member;

async fn require_manager(
    actor: &Actor,
    membership_repository: &dyn MembershipRepository,
) -> Result<Member, UseCaseError> {
    actor.require("member:write")?;
    membership_repository
        .find_by_user_id(actor.user_id())
        .await?
        .filter(|member| member.workspace_id() == actor.workspace_id())
        .ok_or(UseCaseError::Forbidden)
}
