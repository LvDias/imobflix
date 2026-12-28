pub mod account_export;
pub mod agency_rule;
pub mod catalogue_broker;
pub mod cleanup;
pub mod contact_change;
pub mod creci_check;
pub mod invitation;
pub mod marketing_consent;
pub mod member;
pub mod morning_email;
pub mod notice;
pub mod own_data;
pub mod password;
pub mod person_event;
pub mod platform;
pub mod profile;
pub mod push_device;
pub mod session;
pub mod sign_up;
pub mod terms;
pub mod two_factor;
pub mod workspace;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::{Membership, MembershipRepository};
use crate::enterprise::value_objects::Email;

/// Ends an e-mail with a code or a link of the person: an answer to it would carry the secret.
fn questions_to(support_email: Option<&Email>) -> String {
    support_email.map_or_else(String::new, |support| {
        format!("\nDúvidas? Escreva para {}.\n", support.address())
    })
}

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
