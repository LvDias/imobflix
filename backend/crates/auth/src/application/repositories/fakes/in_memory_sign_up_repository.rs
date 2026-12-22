use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{Confirmation, SignUpRepository, UserRepository};
use crate::enterprise::entities::{
    ContactChange, MARKETING_CONSENT_VERSION, MarketingConsent, Notice, ResendBlock, SignUp, User,
    UserData, VerificationCode, VerificationCodeData,
};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Email, Phone};

#[derive(Default)]
pub(super) struct Stored {
    pub(super) users: HashMap<Uuid, UserData>,
    pub(super) codes: HashMap<(Uuid, ContactChannel), (Uuid, VerificationCodeData)>,
    consents: HashMap<Uuid, MarketingConsent>,
    pub(super) audits: Vec<OutboxEvent>,
    pub(super) notices: Vec<Notice>,
    pub(super) contact_changes: HashMap<(Uuid, ContactChannel), ContactChange>,
}

impl Stored {
    pub(super) fn store_code(&mut self, code: &VerificationCode) {
        self.codes.insert(
            (code.user_id(), code.channel()),
            (
                code.id(),
                VerificationCodeData {
                    user_id: code.user_id(),
                    channel: code.channel(),
                    code_hash: code.code_hash().to_string(),
                    attempts: 0,
                    expires_at: code.expires_at(),
                    is_consumed: false,
                    resend_at: None,
                    resend_block: None,
                },
            ),
        );
    }

    pub(super) fn code_mut(&mut self, id: Uuid) -> Option<&mut VerificationCodeData> {
        self.codes
            .values_mut()
            .find(|(code_id, _)| *code_id == id)
            .map(|(_, data)| data)
    }
}

#[derive(Default)]
pub struct InMemorySignUpRepository {
    pub(super) stored: Mutex<Stored>,
}

impl InMemorySignUpRepository {
    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.stored.lock().unwrap().audits.clone()
    }

    pub fn notices(&self) -> Vec<Notice> {
        self.stored.lock().unwrap().notices.clone()
    }
}

#[async_trait]
impl UserRepository for InMemorySignUpRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        Ok(stored
            .users
            .get(&id)
            .map(|data| User::restore(id, data.clone())))
    }

    async fn find_by_verified_email(&self, email: &Email) -> Result<Option<User>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        Ok(stored
            .users
            .iter()
            .find(|(_, user)| {
                user.email_verified_at.is_some() && user.email.normalized() == email.normalized()
            })
            .map(|(id, data)| User::restore(*id, data.clone())))
    }
}

#[async_trait]
impl SignUpRepository for InMemorySignUpRepository {
    async fn create(
        &self,
        sign_up: &SignUp,
        password_hash: &str,
        codes: &[&VerificationCode],
    ) -> Result<(), UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        stored.users.insert(
            sign_up.id(),
            UserData {
                name: sign_up.name().to_string(),
                email: sign_up.email().clone(),
                phone: sign_up.phone().clone(),
                password_hash: password_hash.to_string(),
                email_verified_at: None,
                phone_verified_at: None,
            },
        );
        for code in codes {
            stored.store_code(code);
        }
        if sign_up.marketing_consent() {
            stored.consents.insert(
                sign_up.id(),
                MarketingConsent {
                    version: MARKETING_CONSENT_VERSION.to_string(),
                    granted_at: sign_up.created_at(),
                },
            );
        }
        Ok(())
    }

    async fn find_code(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
    ) -> Result<Option<VerificationCode>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        Ok(stored
            .codes
            .get(&(user_id, channel))
            .map(|(id, data)| VerificationCode::restore(*id, data.clone())))
    }

    async fn replace_code(
        &self,
        code: &VerificationCode,
        _now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        self.stored.lock().unwrap().store_code(code);
        Ok(())
    }

    async fn replace_phone(
        &self,
        phone: &Phone,
        code: &VerificationCode,
        _now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let Some(user) = stored
            .users
            .get_mut(&code.user_id())
            .filter(|user| user.phone_verified_at.is_none())
        else {
            return Ok(false);
        };
        user.phone = phone.clone();
        stored.store_code(code);
        Ok(true)
    }

    async fn mark_sent(
        &self,
        code_id: Uuid,
        expires_at: OffsetDateTime,
        resend_at: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        if let Some(code) = self.stored.lock().unwrap().code_mut(code_id) {
            code.expires_at = Some(expires_at);
            code.resend_at = Some(resend_at);
        }
        Ok(())
    }

    async fn delay_resend(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
        resend_at: OffsetDateTime,
        block: Option<ResendBlock>,
    ) -> Result<(), UseCaseError> {
        if let Some((_, code)) = self
            .stored
            .lock()
            .unwrap()
            .codes
            .get_mut(&(user_id, channel))
        {
            code.resend_at = Some(resend_at);
            code.resend_block = block;
        }
        Ok(())
    }

    async fn count_attempt(
        &self,
        code_id: Uuid,
        max_attempts: i32,
    ) -> Result<Option<i32>, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        Ok(stored
            .code_mut(code_id)
            .filter(|code| !code.is_consumed && code.attempts < max_attempts)
            .map(|code| {
                code.attempts += 1;
                code.attempts
            }))
    }

    async fn confirm(
        &self,
        code: &VerificationCode,
        address: &ContactAddress,
        now: OffsetDateTime,
    ) -> Result<Confirmation, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if stored
            .code_mut(code.id())
            .is_none_or(|code| code.is_consumed)
        {
            return Ok(Confirmation::Refused);
        }
        let is_phone = matches!(address, ContactAddress::Phone(_));
        let is_taken = stored.users.iter().any(|(id, user)| {
            *id != code.user_id()
                && user.email_verified_at.is_some()
                && match address {
                    ContactAddress::Email(email) => user.email.normalized() == email.normalized(),
                    ContactAddress::Phone(phone) => {
                        user.phone_verified_at.is_some() && user.phone == *phone
                    }
                }
        });
        if is_taken && !is_phone {
            return Ok(Confirmation::Refused);
        }
        if let Some(code) = stored.code_mut(code.id()) {
            code.is_consumed = true;
        }
        if is_taken {
            return Ok(Confirmation::InUse);
        }
        if let ContactAddress::Phone(phone) = address {
            for user in stored
                .users
                .values_mut()
                .filter(|user| user.phone == *phone)
            {
                user.phone_verified_at = None;
            }
        }
        let Some(user) = stored.users.get_mut(&code.user_id()) else {
            return Ok(Confirmation::Refused);
        };
        if is_phone {
            user.phone_verified_at = Some(now);
        } else {
            user.email_verified_at = Some(now);
        }
        Ok(Confirmation::Confirmed {
            is_completed: user.email_verified_at.is_some() && user.phone_verified_at.is_some(),
        })
    }

    async fn find_marketing_consent(
        &self,
        user_id: Uuid,
    ) -> Result<Option<MarketingConsent>, UseCaseError> {
        Ok(self.stored.lock().unwrap().consents.get(&user_id).cloned())
    }

    async fn save_marketing_consent(
        &self,
        user_id: Uuid,
        granted: bool,
        now: OffsetDateTime,
        audit: Option<OutboxEvent>,
    ) -> Result<(), UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if stored.consents.contains_key(&user_id) == granted {
            return Ok(());
        }
        if granted {
            stored.consents.insert(
                user_id,
                MarketingConsent {
                    version: MARKETING_CONSENT_VERSION.to_string(),
                    granted_at: now,
                },
            );
        } else {
            stored.consents.remove(&user_id);
        }
        stored.audits.extend(audit);
        Ok(())
    }
}
