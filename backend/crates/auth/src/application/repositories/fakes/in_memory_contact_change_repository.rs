use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::InMemorySignUpRepository;
use crate::application::repositories::traits::{ContactChangeOutcome, ContactChangeRepository};
use crate::enterprise::entities::{ContactChange, Notice, VerificationCode};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel};

#[async_trait]
impl ContactChangeRepository for InMemorySignUpRepository {
    async fn save(
        &self,
        change: &ContactChange,
        code: &VerificationCode,
        checked_password_hash: &str,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if stored
            .users
            .get(&change.user_id())
            .is_none_or(|user| user.password_hash != checked_password_hash)
        {
            return Ok(false);
        }
        stored.store_code(code);
        stored
            .contact_changes
            .insert((change.user_id(), code.channel()), change.clone());
        Ok(true)
    }

    async fn find(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
    ) -> Result<Option<ContactChange>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        Ok(stored.contact_changes.get(&(user_id, channel)).cloned())
    }

    async fn apply(
        &self,
        change: &ContactChange,
        code: &VerificationCode,
        event: Option<&OutboxEvent>,
        notice: &Notice,
        now: OffsetDateTime,
    ) -> Result<ContactChangeOutcome, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if stored
            .code_mut(code.id())
            .is_none_or(|code| code.is_consumed)
        {
            return Ok(ContactChangeOutcome::Refused);
        }
        let is_taken = stored
            .users
            .iter()
            .any(|(id, user)| match change.address() {
                _ if *id == change.user_id() || user.email_verified_at.is_none() => false,
                ContactAddress::Email(email) => user.email.normalized() == email.normalized(),
                ContactAddress::Phone(phone) => {
                    user.phone_verified_at.is_some() && user.phone == *phone
                }
            });
        if is_taken && code.channel() == ContactChannel::Email {
            return Ok(ContactChangeOutcome::Refused);
        }
        if let Some(code) = stored.code_mut(code.id()) {
            code.is_consumed = true;
        }
        stored
            .contact_changes
            .remove(&(change.user_id(), code.channel()));
        if is_taken {
            return Ok(ContactChangeOutcome::InUse);
        }
        let Some(user) = stored.users.get_mut(&change.user_id()) else {
            return Ok(ContactChangeOutcome::Refused);
        };
        match change.address() {
            ContactAddress::Email(email) => {
                user.email = email.clone();
                user.email_verified_at = Some(now);
            }
            ContactAddress::Phone(phone) => {
                user.phone = phone.clone();
                user.phone_verified_at = Some(now);
            }
        }
        stored.audits.extend(event.cloned());
        stored.notices.push(notice.clone());
        Ok(ContactChangeOutcome::Changed)
    }
}
