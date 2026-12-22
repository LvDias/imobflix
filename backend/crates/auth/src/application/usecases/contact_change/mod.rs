pub mod confirm;
pub mod resend_code;
#[cfg(test)]
mod scenario;
pub mod send_notice;
pub mod start;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;

use super::sign_up::code_delivery::CodeDelivery;
use crate::application::repositories::traits::ContactChangeRepository;
use crate::enterprise::entities::ContactChange;
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Email};

pub struct PendingContactChange {
    pub address: String,
    pub code_expires_at: Option<OffsetDateTime>,
    pub resend_at: Option<OffsetDateTime>,
}

pub struct ChangedContact {
    pub channel: ContactChannel,
    pub notified_email: Email,
    pub at: OffsetDateTime,
}

async fn open_change(
    contact_changes: &dyn ContactChangeRepository,
    signed_in: &SignedInUser,
    channel: ContactChannel,
    now: OffsetDateTime,
) -> Result<ContactChange, UseCaseError> {
    contact_changes
        .find(signed_in.user_id, channel)
        .await?
        .filter(|change| change.is_open_for(signed_in, now))
        .ok_or(UseCaseError::NotFound("contact_change"))
}

async fn pending_change(
    delivery: &CodeDelivery,
    signed_in: &SignedInUser,
    address: &ContactAddress,
) -> Result<PendingContactChange, UseCaseError> {
    let code = delivery
        .sign_up_repository
        .find_code(signed_in.user_id, address.channel())
        .await?;
    Ok(PendingContactChange {
        address: address.as_typed().to_string(),
        code_expires_at: code.as_ref().and_then(|code| code.expires_at()),
        resend_at: code
            .and_then(|code| code.resend_wait(clock::now()))
            .map(|(resend_at, _)| resend_at),
    })
}
