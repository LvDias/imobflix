use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{SignUpRepository, UserRepository};
use crate::enterprise::entities::{CodeState, ResendBlock, User};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelState {
    CodeSent,
    CodeExpired,
    CodeBlocked,
    SendFailed,
    InUse,
    Confirmed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChannelStatus {
    pub state: ChannelState,
    pub address: String,
    pub code_expires_at: Option<OffsetDateTime>,
    pub resend_at: Option<OffsetDateTime>,
    pub resend_block: Option<ResendBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Verification {
    pub email: ChannelStatus,
    pub phone: ChannelStatus,
    pub is_completed: bool,
}

pub fn is_confirmed(user: &User, channel: ContactChannel) -> bool {
    match channel {
        ContactChannel::Email => user.is_email_verified(),
        ContactChannel::Phone => user.is_phone_verified(),
    }
}

pub async fn pending_user(
    user_repository: &dyn UserRepository,
    user_id: Uuid,
) -> Result<User, UseCaseError> {
    user_repository
        .find_by_id(user_id)
        .await?
        .filter(|user| !(user.is_email_verified() && user.is_phone_verified()))
        .ok_or(UseCaseError::Unauthorized)
}

pub async fn load_verification(
    user_repository: &dyn UserRepository,
    sign_up_repository: &dyn SignUpRepository,
    user_id: Uuid,
    now: OffsetDateTime,
    max_attempts: i32,
) -> Result<Verification, UseCaseError> {
    let user = user_repository
        .find_by_id(user_id)
        .await?
        .ok_or(UseCaseError::Unauthorized)?;
    let status = async |channel| {
        let address = ContactAddress::of(&user, channel).as_typed().to_string();
        let code = if is_confirmed(&user, channel) {
            None
        } else {
            sign_up_repository.find_code(user_id, channel).await?
        };
        let state = match code.as_ref().map(|code| code.state(now, max_attempts)) {
            _ if is_confirmed(&user, channel) => ChannelState::Confirmed,
            None | Some(CodeState::NotSent) => ChannelState::SendFailed,
            Some(CodeState::Usable) => ChannelState::CodeSent,
            Some(CodeState::Expired) => ChannelState::CodeExpired,
            Some(CodeState::Blocked) => ChannelState::CodeBlocked,
            Some(CodeState::Consumed) => ChannelState::InUse,
        };
        let wait = code.as_ref().and_then(|code| code.resend_wait(now));
        Ok::<_, UseCaseError>(ChannelStatus {
            state,
            address,
            code_expires_at: code
                .filter(|_| state == ChannelState::CodeSent)
                .and_then(|code| code.expires_at()),
            resend_at: wait.map(|(resend_at, _)| resend_at),
            resend_block: wait.and_then(|(_, block)| block),
        })
    };
    Ok(Verification {
        email: status(ContactChannel::Email).await?,
        phone: status(ContactChannel::Phone).await?,
        is_completed: user.is_email_verified() && user.is_phone_verified(),
    })
}
